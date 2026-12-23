# Waters: one water system for every body of water

14 November 2026, revised the same day for surf, mirrored scenery and the view from under water, again for
light under water, after the review of those revisions for
[a lake's own waves](#surf-the-shore-transform-and-the-breaker), and after the review of that for
[the highest surface under a crest](#bodies-and-the-query), which is now a cut of the sheet. Revised 17 November
2026 for the owner's bar: [the look and the speed decide](#proof-and-builder-handoff), and references are
diagnostics. Revised 25 November 2026 after the design review of that day: the cut is made
[coarse to fine](#bodies-and-the-query), so that a game gets the surface in the breakers in time to use it.
Revised again that day after WP19's builder stopped: the query is
[admitted by the tick](#bodies-and-the-query), and no longer waits for a view. Revised after that
revision's review: the carry bound covers an ordinary post, and a post is answered only from
[its own world's state](#bodies-and-the-query). Revised after the review of
[WP21](#a-surf-view-a-running-game-can-afford-wp21): delivery decides it, the distant front is held by
eye, and a held answer ends with its device. Revised 26 November 2026 after WP15's builder stopped: the lens
is [cut from the summed sheet and admitted by a bound](#under-water), and the query stays
[layer by layer](#bodies-and-the-query). Revised after that revision's review: the bound is taken over
the rest places that can reach the lens, a live wake admits the lens with no ceiling, and on a current
the lens cut reads the cascades through the draw's carried place. Revised 12 December 2026 for the owner's
bar of that day, [the water of Grand Theft Auto VI](#the-bar-of-12-december-2026-grand-theft-auto-vi): water
gets [quality settings](#quality-settings-and-presets-wp36), [its cost is cut at the same look](#speed-at-each-preset-wp37),
[thrown water](#thrown-water-spray-and-splashes-wp38) gets an owner outside this module, and
[reflection by ray](#reflection-by-ray-wp39) is planned. Revised the same day after that revision's review,
by a planner of the whole project: particles belong to [`PARTICLES`](../PARTICLES/DESIGN.md), `RAY-TRACING` gives
[the radiance at a hit](../RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8), and WP38, WP40 and WP39 have their
items. Revised the same day after `RAY-TRACING`'s review: [where reflection by ray runs](#reflection-by-ray-wp39)
names candidate preparation and who gives it.
[Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md) ·
[the wave field, `SEA`](../SEA/DESIGN.md). C02, C04, C06, C07, C08, C09 and C12 in
[CONTRACTS](../../design/CONTRACTS.md) and [the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md)
govern. [The water decision](../../design/decisions/E1-GPU-WATER.md), [the port decision](../../design/decisions/SEA-AND-CLOUD-PORT.md)
and the older water designs under [docs/design/modules](../../design/modules/WATER.md) are evidence this design
judged, and it replaces them as the authority for how Thrum's water works.

## Water in play, 16 December 2026

This section describes the running system and supersedes the original exclusions of vessels,
changing river storage and a ride inside a breaker. Historical design alternatives and qualification
criteria below are retained to explain existing controls and consumers. A running scene establishes
implementation. It does not settle motion quality, sustained frame rate or independent review.

Start with the [engine walks and the dock](../../../examples/water/README.md#walks-and-the-dock).
All use Thrum lighting, scene depth, the same committed simulation clock and submitted-frame capture.
The useful comparison is a moving view with real gaps between frames. A fixed sequence is a second
experiment to isolate one change. Inspect approach, overhead passage, exit, reset, a stopped observer
and a change of sun angle. In particular a good silhouette at the instant a wave folds cannot
establish that a trough leads into it, or that its lip lands in water that continues to move.

### What changes each tick

| Owner | State and transfer | Reader |
|---|---|---|
| Game | Controls, punctures, hull pose and mass, prescribed spring discharge and accepted compartment volume | Fixed update, contact requests, local liquid renderer |
| Water map | Bed, body membership, stage and gauge, solved discharge samples and dry thresholds | Query, transport, lens, reflection selection and surface |
| Sea and interaction passes | Wave realizations and response to submitted impulses and pressure loads | Batched query, shading, foam and spray |
| Water optics | Camera-dependent light, visibility, lens coverage and temporal history | Submitted image and optional observation taps |

The [C4 water contract](../../design/CONTRACTS.md) applies to each boundary. An externally held sea
or downstream pool can receive water without changing level. A port has one signed volume per tick.
A spray parcel, a ripple and a rendered jet carry evidence of that transfer. None debits a second
volume. Physical samples of mapped water come through the GPU query mailbox. A late or absent
reading has a counted, reduced analytic fallback without short waves or the wake. A dry reading
is a valid answer. These demonstrations do not implement save, network or multi-domain exchange
protocols. Sharing a seed does not guarantee bit-identical GPU outputs on different devices.

### At the dock

`thrum-water-model::Compartment` represents a vented upright container with constant horizontal
area. It holds a bounded volume in cubic metres. A supply is accepted up to the available space.
Each opening sees the same start-of-tick inside level. Clamp each outside and inside head to the
sill, take their difference Δh and use the signed speed √(2g|Δh|) through the effective area.
`slot` integrates the submerged and free portions of a vertical opening. Long steps that would
cross equilibrium scale only the dominant transfer direction. The result reports the accepted
supply, volume and speed of each stream. A dry exterior drains to the lowest active sill. Filling
or sealing an opening is a gameplay action independent of graphics quality.

The barrel uses a single equivalent orifice. Its centre height is the hydraulic sill.
This point approximation reproduces the chosen stopping height. It omits the gradual
change of coefficient and residual dripping as the last few centimetres uncover the bore.
A puncture cuts an equal-area polygon out of the three-dimensional staves and any band
or stud in the way. Solid, shadow and reflected draws share the cut. Only the affected
strip changes on opening or reset. Each transfer supplies the jet with its own accepted
flow rate, including the last partial step of filling. The depth, litres, signed net flow
and opened plates in the control panel come from the same inventory and commands.

The tap reserves space for the water between the nozzle and the rising mean. It records
release intervals at the valve and posts only the part that has arrived. Given the gap H
to that mean and inlet speed u, the flight takes 2H / (u + √(u² + 2gH)). Solve arrival
and the resulting rise together, up to 12 iterations. The contraction bound here is
supply divided by barrel area and speed, below 0.042. Closing the tap leaves the
falling tail in flight. The separate litre reading covers that tail.

`CylindricalSlosh` uses angular orders zero through six, each with three strictly positive
radial roots of J′ₘ at the wall. The two orientations of each nonzero order share a
frequency. The [tank eigenfunctions](https://ntrs.nasa.gov/api/citations/19680017770/downloads/19680017770.pdf#page=24)
give a no-flow wall. Precompute them on thirteen rings including the centre, with 56
sectors. Remove the area-weighted residual of the sampled surface so the compartment
alone determines volume. Move the surface froth by this velocity, depositing area by
triangle weights across the periodic seam and the shared centre.

The moored workboat has three independently opened ports and eight rail readings. Four load
stations sample the hold and six sample each sealed end. The same sections define the raked
decks and their displaced volume. The barrel uses sixteen readings along the path of its jet.
Requests target two ticks ahead and expire after three. Exterior water drives inflow, including
overflow at the rail. Only the restoring calculation subtracts the vessel's induced displacement.
That subtraction assumes one moored source inside the berth. General traffic needs a way to
isolate the response of each body.

The exterior tests the oriented hold before shading either face of the sea and when sampling
the lens. An interior fragment must see neither exterior colour nor exterior depth. The floor
and the inside of the hull take wetting and sunlight attenuation from the hold's own mean
depth until the compartment opens to the sea. They omit the outside caustic field. The local
liquid currently shades its top and jets, with no second immersed lens inside the hold.
The device test looks for a wet impact in the submitted pixels after opening the middle plate.

The game integrates heave, pitch and roll, with damping, moving water mass and its first moment.
The reaction enters the wave solver through six stationary pressure patches, one per end and
four under the hold. Their integrals reproduce the total force and both moments without sliding
the pressure footprint as trim changes. The oriented interior excludes the exterior sheet
until the submerged hold fills. This is a near-upright, vented, moored test hull. Capsize, trapped
air and compartment partitions would require a different volume and stability model.

The water map, receiver, terrain and four keel supports share the cove bed. Once a
support touches, project heave and small-angle trim and their velocities against the
one-sided constraints in inverse mass and inertia. Use 24 sweeps with no bounce or
tangential impulse. The minimum clearance and vertical speed expose the difference
between a floating hull, a sinking one and a hull resting on the bottom. The pier
is opaque geometry. A single exclusion around it would also cut away the sea between
the pilings.

`RectangularSlosh` stores the nonconstant modes of a rectangular hold, with gravity frequency
ω² = g k tanh(kh), material damping, incident volume and momentum, tilt and freeboard limits.
The mean depth always comes from the compartment. The [modal model](https://www.mdpi.com/2077-1312/9/10/1110)
and the [free-surface correction](https://publications.gc.ca/collections/collection_2011/tc/T29-81-2010-eng.pdf#page=83)
motivate the elevation and moment checks. A small surface grid transports froth from arriving
streams with the recovered velocity. The `Liquid` contribution draws the hold, barrel, falling
streams and droplets in scene light against the captured colour and depth. Its triangle limit is
explicit and overflow is reported. Recent transfers determine stream length, cross section and
flight. A falling packet posts one disturbance on first crossing the exterior.

For both tank shapes, each transfer supplies a position, footprint, volume, immersion
and vertical and horizontal velocity. Project the velocity onto the finite-depth
potential gradients. For a mode with D = k tanh(kh), the kinetic energy per unit
area and density is Dφ²/2. Limit the added impulse by solving the quadratic for
the change of that energy including the previous velocity. A submerged port can
then excite a horizontal wave in the hold without unlimited energy at first wetting.

A stream section follows its launch label. Its area times speed is the accepted
flux, even when gravity stretches the stream. Recenter and rescale each 16-sided
section after displacement. The first transverse mode moves the tap centre, shared
with the impact. Orders two to six deform the section. The inlet approximation
uses [smooth-pipe turbulence intensity and integral length](https://www.afs.enea.it/project/neptunius/docs/fluent/html/ug/node238.htm)
with hydraulic diameter for a slot. Integrate an exponentially correlated transverse
velocity for the displacement variance. The unresolved pressure spectrum supplies
optical slopes and variance with [capillary damping at short scales](https://web.mit.edu/lienhard/www/papers/journal/surface_disturbance_evolution_turbulent_liquid_jets.pdf#page=5).
These are closures. They do not resolve pipe turbulence or atomisation.

High and Ultra can read the scene behind local liquid. Store linear colour and
reverse depth together at eight bytes per pixel. Refresh once after the receiver
if both pool and jets draw. The other route blends the transmission over the loaded
attachment. A jet estimates its rear exit from the local cylinder and evaluates
the corrugation at that second position. Trace reflected and transmitted light in
screen space with up to nine trials and four bisections. A miss cannot recover
hidden scenery. Clamp the fallback to a visible part of the chord so foreground
metal does not appear through the stream. Integrate four sub-exposure paths for
a moving turbulent jet with scene paths enabled, one elsewhere. Neither rendering
nor the visual droplets debit the volume.

### A breaker prepared from swell and bed

A single-valued elevation loses the inside of a tube. `BreakerSection::from_swell` instead prepares
an ordered free boundary on a wet cross-shore transect. Inputs are the measured bed and still
level, section endpoints and one incident spectral component. The component supplies period,
phase, direction and variance. Camera position, observer speed, route duration and art-directed
lip coordinates are absent. An invalid or unresolved transect fails preparation.

1. Solve the periodic incident train at finite depth by Fourier collocation in the moving frame,
   with zero mean transport and the specified variance. See
   [Fenton's steady-wave formulation](https://johndfenton.com/Papers/Fenton88-The-numerical-solution-of-steady-water-wave-problems.pdf).
2. Propagate a packet under gravity. Given the tangential derivative of velocity potential at
   the surface and zero normal speed on the solid bed, solve for the missing boundary velocities
   with the interior Cauchy relation. Move the free boundary, redistribute samples by arclength
   and correct signed area. Extend the downstream reach to attenuate returning waves.
   [Nonlinear free-surface computation](https://digitalcommons.uri.edu/oce_facpubs/207/)
   supplies the physical basis. [Measured plunging profiles](https://www.cambridge.org/core/journals/journal-of-fluid-mechanics/article/plunging-breakers-part-1-analysis-of-an-ensemble-of-wave-profiles/9DA630A5718361A3579618BB022B8F35)
   are a useful check on overturn and first contact.
3. Detect contact on the descending underside. Solve for a moving point crossing a
   moving edge within the step. Only a crossing inside the surveyed reach counts.
   Motion in the absorbing extension cannot create a breaking event on the reef.
   Integrate the signed column and volume flux,
   subtracting the air gap. Continue the resulting surge with a conservative depth-integrated
   finite-volume step. The short-lived cavity is a vented approximation. There is no compressible
   air, full 3D turbulence or resolved droplet mechanics at impact.
4. Overlap consecutive responses in their travelling troughs. Sample by the incoming phase at
   each alongshore station. Oblique incidence makes the break travel along the crest. The
   response replaces the incident component in the section. Independent short waves, capillary
   detail, sky reflection and light through the sheet remain visible.

The current section has 384 intervals and 256 phase steps. Expensive boundary interactions run
at preparation. The renderer samples two periodic four-channel tables with four neighbours per
lookup. Positions and velocities occupy one. A second stores the opposite interface, the distance
to it and the angular limits of clear sky on each side. The two tables occupy about 3 MiB in total.
Auxiliary columns provide volume release, surface position above escaping air and motion of
the falling rim. Near the lip, refraction through the measured thickness can return to air. The
section also occludes the sun and the sky seen in reflection. This treatment approximates the
outgoing light on the far side of the sheet and cannot see unrelated waves beyond the section.
A ray that exits the lip into open sky can also collect direct in-scattering along its
path. Use an exponential integral through the local slab, with an approximate phase
function and absorption at three wavelengths from
[NASA's seawater table](https://oceandata.sci.gsfc.nasa.gov/files/resources/docs/technical/volivch1err1.pdf#page=3).
The [single-lobe phase approximation](https://misclab.umeoce.maine.edu/ftp/classes/OO2011/Readings/Mobley_phase_function_AO2002.pdf#page=4)
does not account for multiple scattering. Exit normals are encoded in two channels.
The spare channel stores the shift from arclength station to material coordinate.
Subtract mesh motion from fluid motion, project it onto the tangent and trace paths
around the periodic solution. Their cycle average removes drift at the wrap. Transport
the fine slope and its footprint by this map. The material coordinate affects detail
only and never feeds back into the incident train or the physical query.

The physical query chooses the highest supporting branch, while the lens uses oriented intersections.
Drawing and contact therefore admit an overhead lip, air underneath and a wet lower surface in the
same horizontal column. A fixed transect represents locally parallel depth contours. A moving
sandbar, a changing sea level, multiple oblique swells or a laterally varying reef need a new
response or a more general solver. Both the reef and the sandy beach walk use the transect
solver. At the beach the centre section runs from 80 to 3 metres offshore on a nominal
one-in-twelve slope, with one incoming component of 2.10 m significant height and 6.4 s period.
Other coastlines can use the cheaper shore transform.

On a surveyed beach, different depths **before** the section inlet can delay parts of the
same crest. Along parallel approaches, integrate the normal wavenumber from the finite-depth
dispersion relation, keeping the incident tangential wavenumber. Use the difference from the
centre approach in periods. A plane bed adds no delay. An incomplete approach survey or water
too shallow for the incident train keeps the original plane incidence. This approximates weak
refraction over a fixed bar. The breaking slope still needs a common section.

The support query, mesh, air release and spray sample the same arrival. The optical cavity
uses the local tangent of that arrival for short rays through the lip. The shallow strip takes
the delay at its inlet and stores the result on the centre clock, so the waterline and drying
film see it once. Preparation stores one delay per alongshore row. The device reads adjacent
delays together from the section texture and the existing cavity buffer.

Successive crests also meet different parts of the wind sea. Estimate the shift of a crest
from the four strongest shoreward contributions within an octave of the swell. Linearise
the time of peak elevation at the inlet, relative to the centre transect. Limit the shift
to one radian and the change in phase speed to half the incident rate. The section and
shallow strip share this clock. Their solved energy and fluxes stay fixed. A lone swell
keeps its original timing. The surface, cache and query each carry four vectors in
their existing uniforms, with no new pass. All maps share the surface layout, including
the accepted wave history. Without a beach the four vectors are zero.

The ride follows the first contact point and the travel of its incident phase along the reef.
With alongshore wavenumber k and angular frequency ω, that intersection moves at ω/k. This is
the speed of the moving break along the shore, not a velocity imparted to water or to a body.
For near-normal incidence or a swell that never overturns, the observation stays wide.

On a plunging reef the sheet can pass within metres of the eye. A single section repeated
along the shore gives the lip a rigid outline. Approximate the transverse response of the
exposed water to the air it displaces with four short gravity waves. They travel in both
directions along the crest and close on the incident period. At a fixed forward speed,
bound their combined vertical velocity variance by the air-to-water density ratio times
that speed squared. Limit the sum of their steepnesses to one and their combined excursion
to an eighth of the incident amplitude. Fade them out at the higher of the still level and
first contact. This is a still-air estimate for the open tube. The beach uses its run-up
solution and the broken water keeps its own energy balance.

The support query, drawn sheet and rim release use the same height and vertical speed.
Two smaller rings resolve the nearby fold in the surface, depth, motion and lens passes.
Water just overhead began offshore. Centre those rings halfway back along the section's
horizontal reach, measured from the centre of the eye's metre-wide cell. Limit the shift
so the outer of the two still covers that cell with half a metre to spare. Snap the
centre to the quarter-metre grid. Its opening and the lens cut follow the same nodes.
At each join the finer ring takes the coarser ring's tangents, normal and drift
from the same nodes as its position. Interpolate these at the intervening vertex
so both sides shade the fold continuously.
The section tables, triangle count, offshore spacing and spray budget stay the same.

The rim inherits short-wave displacement and speed at its material station. Wind relative to
the jet drives shear. At contact the sheet throws a fan with the incident speed, whose flight
as a coherent sheet is limited by the impact width divided by that speed. Later spray samples
the discharge from the collapsing cavity. These three sources share wind and gravity. Their
parcel sizes, duration of breakup and drag are approximations. The treatment separates
[jet impact and air release](https://agupubs.onlinelibrary.wiley.com/doi/full/10.1029/2019GL082831).

An airborne parcel keeps its release time as the crest moves on. Its droplets share one
gust at the scale of the launch spread. Each size responds over its own drag time. Fine
mist spreads across its path as it takes up the wind, redistributing the projected area
of each plume without increasing the number of parcels.

A section with a resolved impact uses its rim as the sole source of airborne crest spray.
At first contact the jet meets different faces of the short wind waves along its length.
The speed normal to the receiving surface opens the spray fan. The remaining energy
drives motion along the surface. If a frame arrives late, estimate the slope at contact
from each band's slope and horizontal orbital velocity, using the band's RMS wave number.
Hold that launch through the flight so later waves cannot steer airborne spray.
Allow the three mist sizes to spread with the opening of the fan. Limit the
projected area of each plume to twice its original area and reduce its density
in proportion. The larger drops keep their individual paths.

The coarser sheet supplies the vent and post-impact roller. Its one writer per four-by-four
block is a deterministic function of the world block. The parcel budget stays fixed.

A plunging section also reads the air still under the film. The simulated stock fixes column amount.
One unit of collapse discharge corresponds to 12 cm of air. The depth distribution is an
exponential closure using the stock lifetime and rise speed of a representative 2.5 mm bubble.
[Observed void fractions and sizes](https://agupubs.onlinelibrary.wiley.com/doi/full/10.1029/2009JC005614)
motivate a spread of air beneath the impact. This approximation neglects the size distribution
and treats other births in this grid as equivalent columns. It does not convert an arbitrary
surface foam texture to entrained air on other shores.

The wet segment starts on the lens. Eight progressively longer steps cover the nearest
eight scale heights. Each reads the existing two stock endpoints with the same hold and
drift as surface foam. Area per volume times one minus the mean scattering cosine gives
the transport coefficient. The device test integrates the spherical optical paths in double
precision as a check on the shader constant. The incident diffuse field loses light with
depth using a [diffusion approximation](https://www.spiedigitallibrary.org/journals/journal-of-biomedical-optics/volume-13/issue-4/041302/Tutorial-on-diffuse-light-transport/10.1117/1.2967535.pdf#page=2).
Higher facet orders resolve individual bubbles close to the eye in the same air fraction,
bounded to a short traversal. A proven dry lens bypasses this work.

### Wind and light on the walks

The four walks keep SEA's phase lattice. Wind speed and the body's fetch set short-wave
power through the [Elfouhaily spectrum](https://archimer.ifremer.fr/doc/00091/20226/17877.pdf)
with a neutral [COARE drag estimate](https://journals.ametsoc.org/doi/full/10.1175/JPO-D-12-0173.1).
On short fetches the developed spectrum can assign almost the same surface slope
to a light breath of air as to twice that wind. `thrum_water_model::wind_chop`
checks whether the wind sustains each wave. For angular wave number k, phase
speed c and friction velocity u★, compare the [Plant input rate](https://doi.org/10.1029/2008JC005238)
0.04 (u★/c)² kc with [bulk viscous loss](https://doi.org/10.1103/PhysRevFluids.8.104801)
4νk². Both are rates of change of variance per second.

**Fetch approximation.** Where losses exceed input, reduce variance by
exp(−(loss − input) fetch / group speed). Differentiate the spectrum's
gravity–capillary dispersion for the group speed. Leave positive growth
to the developed spectrum. This is a finite travel estimate for clean water
(ν = 10⁻⁶ m²/s). Wind variability, surface films, temperature-dependent
viscosity and airflow around individual obstacles remain unresolved.

Prepare once per forcing. Apply the same rule to the short-wave lattice and
the statistical slope tail, keeping the phases and SEA's long wind component.
Incident swell, shoaling and wakes have separate sources and receive no such
filter. The live wind response blends the resulting powers. Tests check the
phase identities and total slope energy against radial integration, and the
travel estimate against a numerical group speed and time integration.

Above the lowest surface detail setting the optics pass resolves the visible part of
the 1–7 cm tail in 24 directions. It subtracts the corresponding slope variance from
the statistical reflection. A renewing current can need two sets of phases. Low keeps
that power in the distribution. A folding sheet retains its material-coordinate detail
at every setting. These are optical slopes with no additional physical height.

The presentation time used by the rest of the sea sets the phase. For each of
the 24 wave numbers k, evaluate the angular frequency √(9.80665k + 0.0000728k³)
and reduce the phase modulo one turn in double precision. An exposure filter
attenuates motion and a smooth cutoff from half to all of the temporal Nyquist
frequency sends the unresolved energy back to the distribution. Upload the
wave vectors, phases and gains once per view (384 bytes). This saves a separate
dispersion calculation in every nearby fragment. No extra clock is integrated.

The exposure interval belongs to the accepted presentation. A new picture uses
the time since the last accepted one. Holding that instant reuses the exposure
for short waves and spray while motion vectors still use zero elapsed time.
A cut or discontinuity starts with instantaneous exposure. Capturing or discarding
a candidate cannot change the interval used by the next picture. The spare fourth
wave-group component carries the spray interval capped at 1/30 second.

The direct solar reflection uses the same two-dimensional slope covariance as the sky.
Use a [Gaussian slope density](https://userpages.umbc.edu/~martins/PHYS650/Cox%20and%20Munk%20Glint%20paper.pdf)
at the half-vector, broadened by the projected disc from the environment. The
[Smith projected-area factor](https://jcgt.org/published/0003/02/03/paper.pdf) uses
[Walter et al.'s approximation](https://www.cs.cornell.edu/~srm/publications/EGSR07-btdf.pdf#page=7).
When the view leaves the last visible quadrature node, the projected area tends
to zero. Continue its grazing limit with unit Fresnel and the same sky window,
including occlusion by an overturning sheet. The six solved river stations
exercise this case with an opaque panel against the near plane.
A peak bound limits isolated flashes in the half-float scene. Hollow puddles keep the
wider contact response. Foam sees directional irradiance on the oriented film. A wet
shore blends out the air-side highlight across the shallow layer.

A finite disc covers more than one reflecting facet. For a patch with
mean slope *m*, write *h* for the sum of the eye and light directions
in its tangent frame. The facet must satisfy
`h.xz + h.y × slope = 0`. Broaden this residual around the mean
slope. Each transverse component of a uniform small disc has variance
`radius² / 4`. Project those two components into slope coordinates at
*m* to get a covariance *D*. A projection around the slope that
reflects the centre of the Sun becomes singular near the horizon.
It used to light the sea even tens of degrees away in azimuth.

With sea covariance *C* and slope *s* that reflects the disc centre,
use *C + D* for the density. Estimate the reflecting facet by the
conditional mean `m + C (C + D)⁻¹ (s − m)` for the conversion from
slope to solid angle. This first-order approximation uses the same
two-dimensional inverse as the density. It adds a matrix-vector
product only inside the highlight, with no new samples or storage.
The mean-slope and zero-radius limits retain the centre response.
The [coastal sunset](../CLOUDS/DESIGN.md#cloud-and-weather-transition-tests)
compares the glint under the Sun with the sea below the headland.

For the unregistered bed, shift the perspective copy by the difference in bottom
intersections between the local and level Snell rays. Keep the actual sampled distance
for attenuation and the incident pixel for contact. Submerged bodies use their own
traced intersections. The differential is an approximation that preserves the visible
bed at grazing angles. It cannot reveal geometry hidden from the camera.

The walks can share the cloud sky and its Sun shadows. At preparation, first try the
ordinary water layout and pack mirror depth if needed. Fit the complete receiver even
when Low uses the stand-in for reflections. A cloud-lit walk without mirror planes can
still require 15 fragment uniforms on a device admitting 12. On a constrained mapped draw, the three
lens mesh buffers are needed only by the separate compute pipelines. Their fragment
slots can read the existing water, map and optics records as read-only storage. Compute
keeps its original layout. A receiver without a lent foam texture can omit its placeholder.
A registered lease retains its binding even before residency. Validate the final layout
against device limits. This case adds neither copies of the records nor another pass.
Cloud cost remains separate from the water quality comparison. Compare dry, clear and
cloud-lit runs at identical clocks and camera poses. The example scales weather
chart resolution with the Sun chart. Low uses 64, Medium and High 128, Ultra 256
samples per side. Increasing cell width in the same proportion keeps the physical
reach of all four levels. The weather model and volume dimensions are unchanged.

#### Detail in the hollow and across the footprint

For each wind band, preparation integrates the power surviving cubic reconstruction on
the actual Fourier lattice. The tensor that maps those slopes back to the original
two-dimensional covariance is constant until the next spectrum change. A resolved
pixel interpolates **raw second moments** as well as mean slope. As its footprint grows,
roughness takes over from moving structure. The lowest surface detail uses the original
filtered moments. A single spectral line and moving mixtures both have CPU checks.
The 48-byte uniform extension also carries the variance for the far side of the lip.

Within a breaking section, prepare signed distance from the same material panels,
indexed by station, height and phase. A ray crossing the wave also crosses phases at
the measured oblique delay. Derivatives include that delay. At the highest surface
detail the first crossing on the water side gives the second interface of a jet.
Apply extinction over that length, estimate the fraction of facets above the critical
angle, and transform solar solid angle through Snell's law. On the air side the
second hit can be water or foam on the opposite wall. Evaluate that patch with the
same illumination and transported stocks. This is a bounded second hit. Paths after
total internal reflection still use an approximation.

The 96 × 48 × 64 table holds eight signed bytes per cell in the immutable end of the
surf cache (2.25 MiB). Each search stops after twenty steps at most. A missing impact,
insufficient binding space, coarser settings or a ray outside the local chart leave
the cheaper exit plane and sky window available. Two uniform rows carry the transform.
The floor seen through the incident pixel stays valid right to the viewport boundary.
Only the offset lookup can leave the frame. The Metal check uses all four edges of
a 257 × 145 view of a level submerged panel.

A short wave can throw the sampled floor across a piling. For the refraction
direction, estimate the radius of the patch being averaged at the bed as a
quarter of the depth times the unresolved slope deviation. The quarter is
the near-vertical Snell derivative for water. Filter the mean slope in each
band by the Gaussian transfer at that radius. The lighting normal still uses
the full slope. Overturning sheets use their oriented normal for both.
This approximates [rough refraction](https://www-sop.inria.fr/reves/Basilic/2012/DBSHR12/tvcg.pdf)
with an existing depth buffer. At the higher see-through settings a disagreement
in depth can trigger one further projected gather at the candidate's depth.
Accept it only on a consistent surface behind the water. Disoccluded scenery
outside that buffer still falls back to the original view.

The table also stores the material coordinate of the nearest panel in signed
16-bit pairs. This costs a further 1.17 MiB per impact chart. At the second hit,
differentiate the interpolated label across the wall, project into its tangent
plane and filter three wind bands there. The transmitted beam lights foam on
that wall. Outside the table use the cheaper plane estimate. The chart ends
in the bed's relaxation zone. The response and horizontal phase correction
relax to the incident wave on both open sides, including in the CPU query.

#### What keeps the surge moving after impact

In the depth-integrated solve, form the mechanical energy balance with the same
two states and signal speed used for mass transport. Positive losses in converging
cells can feed the roller. Scale them together so they never exceed the net loss
of the closed section in a substep. Numerical dissipation contributes to this
estimate. Transport the resulting energy with the liquid flux, together with the
first moments of injection position and age. At fixed depth h, specific energy k
decays according to dk/dt = −k³ᐟ²/h.

A separate band in the section texture holds those moments, k and dissipated
power per area at fixed stations (about 1.53 MiB on the reef). The CPU query
and GPU surface use the same four transverse harmonics, evaluated at that release
position and age. Across the crest their mean is zero. Bound RMS elevation by
2k/(3g) and RMS vertical speed by √(2k/3). The pressure approximation represents
[roller fluctuations](https://staff.civil.uq.edu.au/h.chanson/reprints/etfs_09.pdf).
The solver still owns water volume, discharge and first contact.

For the optical source reserve 6.5% of the decay power, the low end of the
[measured range for air entrainment and splash](https://researchportal.bath.ac.uk/en/publications/void-fraction-measurements-in-breaking-waves/).
Charge for carrying air through one 0.637 m rise length and ejecting an equal
volume of water at speed √(2k). Use the larger of that gas flux and the vent
flux where they overlap. Convert flight time and droplet area per volume into
coverage within the existing spray budget. The physical experiment informs
the scale. This particular partition and transverse spectrum are closures.

For fresh film, weight the six existing grain bands by projected area per
logarithmic bubble size, proportional to radius to the power −1/3 above the
[Hinze scale](https://pdodds.w3.uvm.edu/files/papers/others/2002/deane2002a.pdf).
Use derivatives of the same four values in each band for the illuminated normal,
retaining unresolved coverage in the mean. Older film favours larger islands.

#### Material transport and column queries

The bubbles underneath an overhang move with the trough. Project in material order,
retaining the first liquid surface above the bed at each station. Two phases share
a texel in the existing section texture. The 384-panel run adds about 0.77 MiB.
Use its elevation difference to decide wetness and its horizontal velocity for the
transport step, reusing that result at the shore. The order of nonzero contributions
and the ownership of the stocks are unchanged.

The coverage estimate combines coarse patches on transported labels with fine gaps
on the sheet. Filter the unresolved part of the distribution against the local footprint.
Fresh and ageing stocks set the share of rolling whitewater and thin wash. The
[measured whitecap spectrum](https://www.frontiersin.org/journals/earth-science/articles/10.3389/feart.2019.00014/full)
uses equation 7 at the three liquid absorption coefficients already used by the jet.
The remnant retains this spectral shape with an assumed mean albedo of 0.18.
Both are approximations to area averages under the actual hemispherical and direct
light. They do not measure the albedo of an individual bubble.

For a CPU column query the solved cross-shore displacement shifts the centre of
each projected bound. The remaining spectral contribution still uses a conservative
radius. Keep a material cell whenever all four corners cannot exclude the column on
the same side. The reference comparison includes actual reversed panels, every
crossing and the highest accepted branch, even with no incoming power or an edited
datum. The accelerator cannot decide a hit.

### Interaction, light and cost

The walk posts a pressure footprint for immersed volume and a separate impulse when an alternating
sole crosses the surface. Relative motion sets drag work. A seek clears the stride instead of
accelerating a body across the map. A real hit, moving hull and breaking lip seed different spray
trajectories. The bounded water pass supplies contact spray until the shared particle renderer is
available. A slower foam setting keeps admitted impacts until the next solve. Each burst
retains its tick and gets a separate slot. Submission commits the queue, a reset clears it,
and excess arrivals count toward the dropped-impact report. The outstanding `PARTICLES` dependencies of WP38 and WP40 still apply.

The fallback cut first bounds the maximum horizontal reach of each candidate cell.
On a constant-level coast the depth cap on wave variance also bounds the sum of absolute
amplitudes by Cauchy–Schwarz. Add the maximum crest throw, allow for swash above the
still level and exclude only cells unable to reach the column. The remaining cut uses
the original triangles and interpolation. Keep the general bound for a moving stage.
For the view, eliminating height between pairs of frustum planes yields conservative
horizontal bounds even with unknown vertical motion. This keeps the cache from computing
columns that cannot reach the image. An unforced wake with zero initial endpoints retains
its clocks and support but skips spectral integration until the first disturbance.

Water quality uses the existing recipe and settings boundaries. The production paths keep
their fallbacks. Each optimisation has a separate correctness or comparison question.

| Work | Mechanism | Required comparison |
|---|---|---|
| Map and support | Share unchanged declarations and origins. Flood changed domains at the tick. Compare prepared sill ranks at display time. | Fresh connectivity on both sides of a sill, including a one-ulp clearance |
| Interaction | Sum shared pressure sources per region. Prepare bounded strips of future window labels before a translation. Rebuild on a cold start or topology change. | Height trace vs direct summation, translated labels vs a fresh flood, delay and peak work |
| Refraction | Preserve per-pixel opaque distance even at reduced colour resolution. Pick a valid deeper representative behind a silhouette. | Slow bank pan past a partly emergent rock, odd extents, high and reduced quality |
| Reflections | Sample the visible wet surface to choose mirror heights, including sloping charts. Retain the screen and environment paths elsewhere. Select fixed quadrature bounds per facet order and omit zero projected weights. | Pan off screen, change gauge and resize while history is live |
| Lens and shafts | Bound possible water from waves, chart, wake and rain. Only a proven dry view can skip work. | Immersion and emergence, held rain and changing flow |
| Caustics | Project and filter incident light at the depth rungs. Each horizontal filter texel stores four neighbouring columns for the vertical pass. Supported isolated flow charts can deposit integer flux into cells. Other cases retain sheets. Publish a neutral field in darkness. | Mean energy, focused contrast, shadows, first sunrise, frame cost with equal observers |

For a timing comparison use the same extent, quality, recipe, sun, controls, path, warm-up, sample
clock and observation mode. Record contention and frame-time tails. Counts of passes, median time
under contention, nominal capture rate and display cadence are different measurements. Preserve
the [WP41 tripwire](#a-cost-tripwire-that-trips-is-answered-by-the-builder-not-by-the-script-wp41)
and its consumer names. See the [river ownership and routing](../RIVERS/DESIGN.md#the-routed-reach)
for level, flow and wet-bank support.

## The request

The owner, 14 November 2026, about the `SEA` module:

> Please make sure the sea work is actually thinking about water as a whole. So puddles, rivers, water falls,
> streams, lakes, and more. We want something that's built cohesively.

Earlier the same day, of clouds, and read by the lead as governing water too:

> The agent should look at that work from first principles and figure out how to design the best possible
> atmospheric system for the thrum game engine.

> We can fully reuse anything from broadsides, but it's there as a resource where it's useful, it shouldn't dictate
> design.

And on 10 November, from [the module list](../ARCHITECTURE.md#the-owners-request): "wants water and clouds finished
and consolidated".

Later the same day, overturning three assumptions of this design's first version:

> Scenery reflections we must have, that's a main stay in high quality modern games. That's the standard we're
> after. Camera being able to go under water we need to support as well. Breaking waves is something we'd like
> to have as well.

So water reflects scenery the camera cannot see, the camera goes below the surface, and waves shoal and break at
a shore. The three mechanisms are [surf](#surf-the-shore-transform-and-the-breaker),
[mirror views](#mirror-views-scenery-the-camera-cannot-see) and [the view from under water](#under-water);
[judged from first principles](#judged-from-first-principles) says what each replaces.

The first version of that revision drew the view from under water without caustics, without shafts of light
and with an exposure metered from the sky. The lead's task of the same day, on the bar the owner's words set:
"The WATERS re-plan of that day left out caustics, underwater light shafts and exposure that adapts under
water, which are standard in high-end underwater views; bring the underwater view up to that bar". All three
are [light under water](#light-under-water-caustics-shafts-and-the-meter), and they are one mechanism.

Until 14 November `SEA` planned an open sea and nothing else, and inland water lived in designs no module was planned
from. This design starts again from what a game needs of water, settles one system that every body of water is
data for, and says which module builds each part. It keeps what the sea design of 13 and 14 November settled
wherever that holds for all water, and says where it does not. [Judged from first principles](#judged-from-first-principles)
gives each verdict.

### The bar of 12 December 2026: Grand Theft Auto VI

The lead's task of 12 December 2026, which gives the owner's words and decisions of that day:

> Owner (12 Dec): we want GTA VI-quality water. [...] Owner decisions on it: (1) Keep the 120 Hz target, but be
> realistic: full effects may not reach it on this Mac, so water gets quality settings. 30 fps is the floor,
> even if it may not be reachable here yet; see how far we can get. Never delete meaningful quality because it
> is expensive: keep it as a setting that more powerful machines can enable. (2) Spray, splashes and other
> particles: decide where they fit in the engine, in Waters or elsewhere. (3) Ray-traced reflections on water:
> yes, try them, under the same quality-settings rule.

**The research, judged as evidence.** The lead's research note (`tmp/water-research/gta6-water.md` in the main
checkout, 12 December) was read against this plan and the retained records. It holds up, with two corrections.

- Rockstar has published nothing on how the game's water works. What is known is how it looks and behaves, from
  the trailers, Digital Foundry's review as other outlets report it, Rockstar's statements in Edge, and a former
  Rockstar water artist. So the bar is a list of looks and behaviours, judged in words as every bar here is, and
  no technique is copied from it. Floods, storm surge, surfing and hulls that displace volume are rumour and set
  no bar.
- On mechanisms the plan already carries almost every behaviour that is evidenced. The table below gives each.
- *Correction 1.* The note says crest spray is parked with WP30. Its pass is in the tree and runs: in the
  8 December Gale record it is the second largest water pass.
- *Correction 2.* The note's 15 ms to 21 ms are the 30 November figures at a 1440p output. The record that
  matters now is [8 December's](#speed-at-each-preset-wp37) at the showcase's extent: the whole frame's GPU span
  in the Gale chase is about 22 ms on the Apple recipe, which is over the 30 frames a second floor and well short
  of the display's refresh.

| What Grand Theft Auto VI's water is seen to do | What carries it here | What this revision plans |
|---|---|---|
| An open sea that roughens with the wind, and storm seas | The wave field at Calm to Gale (WP2, WP10). Sharp Gale crests (WP30, WP35) are parked for the racer | Nothing new |
| Sheltered water is calmer, and rough water rocks a boat by where it is | Fetch gains and the island's lee (WP12); the body query (WP5, WP19, WP21) | Nothing new. Shelter behind authored walls and buildings is not an input of the gains; it is a small addition when a scene has a harbour, and the forest has none |
| Colour from pale shallows to deep blue, the bed seen through | Optics and see-through water (WP8) | Nothing new |
| Water keeps reacting after what stirred it has stopped | Interaction waves (WP6) | Nothing new |
| Foam at wakes and whitecaps; surf on beaches | Whitewater (WP7); surf (WP12, WP13). Rolling lines of surf (WP20) wait for a planner | Nothing new |
| Ray-traced reflections on rivers and small water, screen-space on large water | The screen and up to two mirror views (WP8, WP14, WP24) | [Reflection by ray](#reflection-by-ray-wp39), WP39 |
| Spray, rooster tails and splashes from boats, airboats and impacts | Windblown spray from sea crests only | [Thrown water](#thrown-water-spray-and-splashes-wp38): WP38 for hulls and impacts and WP40 for breaking waves, drawn by `PARTICLES` |
| Under water: filtered light, life lit from above, divers' torches | The lens, caustics, shafts and the meter (WP15, WP16, WP26) | Nothing new. Lamps in the water's medium are not planned: no scene has one under water |
| Rivers, canals and swamp channels; an airboat parting reeds | `RIVERS`; reeds are `VEGETATION`'s, reading this module's body records | Nothing here |
| Rain on water, puddles that linger, ground that dries | `PUDDLES` | Nothing here |
| Flatter water and softer reflections on the weakest console | Capabilities and the governor's knobs (WP11) | [Quality settings and presets](#quality-settings-and-presets-wp36), WP36 |
| The whole world at 30 frames a second from a 1440p render | The Gale chase alone is about 22 ms on the Apple recipe | [Speed at each preset](#speed-at-each-preset-wp37), WP37 |
| Many kinds of water in one large map, from the ground and the air | The map, joins and charts, proved on a 200 m island and the V1 valley | Nothing here: the forest showcase and the racer exercise it |

Work packages already Done keep the bars they were accepted against. Grand Theft Auto VI is the bar for the
cues this revision adds, W13 to W15.

## Purpose and scope

| User | Needs | What that requires of the design |
|---|---|---|
| A teaching demo, often in Chrome: a sunset over the sea, a lake under hills, a stream into a pond, rings from a dropped stone | Water that looks right, at the display's refresh, with only the parts the demo shows | Mechanisms with an oracle; every part beyond still open water optional, at no cost when left out |
| A game | Things that float, drift with a current and feel a wake, on any water, with the same forces whatever the camera or the device does | One physical profile on every recipe; forces from the water's own state; one query for all water |
| `CLOUDS` and `ATMOSPHERE` | A surface lit by the one sky and shaded once | No private sky, exposure or reconstruction |
| The planners of `RIVERS` and `PUDDLES` | A place for running water and rain water that needs no second surface, optics, foam or query | Every body is data for one map; the seams are proved here on stand-ins |

**Every body of water a game needs, and what carries it.** Water is four things, described under
[mechanisms](#one-water-in-four-parts): a map that says where it lies and how it moves, waves that ride on it,
material it carries, and one optics. A kind of water is a row of data for those four.

| Body | Where it lies (the map) | Waves | Whitewater | Built by |
|---|---|---|---|---|
| Open sea | A level; no bed in reach | The whole wave field | Breaking crests, hulls | `SEA` (the wave field), this module |
| Coast and beach | The sea's level meeting a rising bed, and the sand its waves wash | The field, its long waves turned, shortened and raised by the bed until they break, then held by the depth, with a remainder that runs the waterline up and back | Breaking crests and the bores they become, the shallows and the swash | This module |
| Lake, pond, pool, canal, flooded hollow | A level filling the hollow around a seed | The field at the body's fetch | Hulls; the lee shore | This module |
| River and stream | A chart: a sloping level and a current | Ripples carried by the current; roughness where it runs fast | Where the flow loses height; at rocks | The seam and a stand-in channel here; `RIVERS` |
| Waterfall | A fall joining two bodies | None: the sheet has its own streaks | The sheet as it breaks up; the plunge | `RIVERS` |
| Puddle and standing rain water | A level filling a small hollow, rising with rain | Rings from drops and feet | None | A level that rises and falls here; `PUDDLES` |
| Wet ground | No body: a wetness the ground's material reads | | | `PUDDLES`. The sheen and foam on sand the waves wash are this module's [film](#the-surface-and-the-frame-contract) |

**Commissioned in this module:** the shared system, and still open water on it: the sea, the shore, and lakes,
ponds and pools. Cues S1 to S7 of the sea brief and W1 to W12 below, on `mac-metal` and `chrome-webgpu`, lit only by
`ATMOSPHERE`'s products. The wave field is `SEA`'s, built by its WP1 and WP2 and unchanged by this design.

**Companion modules**, from [their briefs](../ARCHITECTURE.md#rivers-and-puddles): `RIVERS` (rivers,
streams and waterfalls) and `PUDDLES` (rain, puddles and wet ground).

**Added on 12 December 2026**, by the owner's decisions of that day: [quality settings and presets](#quality-settings-and-presets-wp36)
(WP36), [speed at each preset](#speed-at-each-preset-wp37) (WP37), the water's side of
[thrown water](#thrown-water-spray-and-splashes-wp38) (WP38) and of [reflection by ray](#reflection-by-ray-wp39)
(WP39). Cues W13 to W15. Particles are drawn by [`PARTICLES`](../PARTICLES/DESIGN.md) and a ray's hit is
shaded by [`RAY-TRACING`](../RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8), as
[track 11 of the module list](../ARCHITECTURE.md#track-11-water-to-the-bar-of-grand-theft-auto-vi) settles.
Thrown water is two work packages: WP38 for hulls and impacts, and WP40 for breaking waves.

**Limits of the current scenes**

- The reef supports an inside view and overturn. Mean set-up, longshore drift, rips and evolving
  bottom contours remain outside this transect calculation.
- Spring storage changes during play. Propagating flood fronts and dam breaks need a spatial
  unsteady solver with conservative edges.
- The dock has local liquid inside a vessel. Overlapping mapped bodies at arbitrary heights,
  drops left on the lens, suspended bubble clouds and upward focused light need further work.
- The fleet exercises pressure interaction and flotation. Validated planing trim, the attached
  sheet on a hull, multiple independent interaction windows, distant Kelvin packets, persistence
  and multiplayer qualification remain open. Ice and snow belong elsewhere.

The seams the water decision asks for are kept: causes are plain records with stable IDs, forces never depend on
the camera, and no water state would cross a network.

**Current ownership.** `thrum-sea-model` and `thrum-sea` provide the spectrum and GPU
fields. `thrum-water-model` holds the map and physical models. `thrum-water` supplies
the runtime passes and query boundary. `thrum-river-model` prepares the chart products.

## Cues

S1 to S7 are the sea brief's, and each is something a user above needs. W1 to W6 are what water as a whole adds,
and W7 to W9 are the owner's of 14 November. W10 to W12 bring the view from under water to the bar the owner
set that day. W13 to W15 are the owner's of 12 December, and their bar is the water of Grand Theft Auto VI. The bar for the sea is the sea and wakes of Sea of Thieves; for
inland water and for mirrored scenery it is the lakes, shores and streams of Red Dead Redemption 2; for surf it
is the beaches of Horizon Forbidden West; for the view from under water it is Sea of Thieves again, and for
the light in it the shallows of Subnautica. All in
words, at the display's full refresh.

The last column says what tells each cue from its substitute. For light, wakes and foam that is something seen
in the running scene, under [the bar](#proof-and-builder-handoff); where theory or the model is named there as
a diagnostic, it finds the cause of a look that is wrong and decides no item. What a game reads, the frame
contract and what one pass hands another are still tested.

| Cue | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **S1** Open sea from the waterline to the horizon: wind sea over swell, no repeating tile, crests that sharpen with wind | Glassy calm to gale presets; camera 1–40 m above the water and a 1–20 km vista; noon, low Sun and twilight | One tiled FFT patch. Rejected by a 40 m view of a kilometre of sea, and by the long waves matching the CPU model at points a patch length apart |
| **S2** Bodies float: a small float and one hull rise, pitch and roll with the waves they sit on | One craft and eight floats; rest to 15 m/s; the GPU field read through one batched asynchronous query, one to two ticks late, never synchronously | Scheduled bobbing, or a CPU copy of the waves. Rejected by a float riding a wake crest that only the GPU holds, and by a count of blocking reads that stays zero |
| **S3** A wake that is water: it spreads behind a moving hull, persists after the hull stops or turns, and lifts a float it crosses | Displacement speeds to planing; turn, coast and restart; 3 m/s and 12 m/s, with theory's wedge angle and crest travel as a diagnostic | A wake decal, or a constant-speed wave equation. Rejected by arms that narrow from 3 m/s to 12 m/s with transverse crests between them, by a crest that keeps travelling after the source is removed, and by a query's wake height, which must be the wake's own state |
| **S4** Foam that is material: born where waves break and where the hull meets water, carried by the water, thinning and vanishing with age | No foam on a calm sea or at rest; whitecaps scaling from fresh breeze to gale; a trail that outlives its source; no stamped or tiled pattern | Foam drawn from the present wave shape. Rejected by a trail that stays where the water carried it after the hull has gone, and by two views a tile length apart |
| **S5** Sea optics: the sky and Sun reflect, colour deepens with depth, the Sun glitters, cloud shade dims it once | G3s sky from dawn to night; screen-space reflection with the environment product as fallback; `CLOUDS` shade when present | A private sky or exposure, or a frame that only looks right at one exposure. Rejected by the waterline seen against terrain-lit ground from dawn to night, and by a reflected panel and a bed under water whose colour over the exposure scale holds at two exposures and carries the camera's air once. The optics equation is a diagnostic |
| **S6** Stable in motion: no shimmer, ghosting or history smear under reconstruction; cuts and rebuilds reset cleanly | TAAU on portable and Chrome, MetalFX on Apple tile; motion, reactive and reset written per the frame contract | Zero motion on a moving surface. Rejected by motion read from submitted frames against the surface's known displacement |
| **S7** Controls a visitor can use: wind, swell, time of day and a field overlay, on Mac and in Chrome | The typed controls of `CREATOR` | A control that restarts the sea. Rejected by a wind change in motion with no pop |
| **W1** Water lies where the land holds it: a level surface that ends in a clean line where the ground rises | A sea, a lake above it and a pond in one view; levels raised and lowered while the scene runs; from the shore and from 40 m up | A water plane drawn through the terrain, or a sheet joining two levels. Rejected by a hollow beyond a ridge that must stay dry, and by a top-down view classified from the CPU model |
| **W2** Shelter and shallows: a lake is calm while the sea runs, waves fade as water shallows, and on a beach the waterline runs up and back with them | Glassy calm to gale; fetches of 200 m to open sea; depths from 10 m to the waterline; a beach of 1 in 10 at a fixed stage | One wave height for all water, or a waterline pinned to the still level. Rejected by the lake's measured height against its fetch in a gale, by a wave that reaches the beach at full height, and by the waterline's travel under one regular wave |
| **W3** The ground shows through the shallows and the shore reflects in still water | Depths from the waterline to where the water type hides the bed; calm to breeze; the far shore, hills and a tree on the bank on screen | An opaque sheet with a painted edge, or a sky-only mirror. Rejected by a bed that shows through the shallows and fades with depth into the water's own colour, with the optics equation as a diagnostic, and by a reflection that must join its source at the waterline |
| **W4** Rings on any water: a dropped stone or a hull raises waves that travel at the speed the depth gives and die at the shore | Depths of 0.25 m to deep; rings and wakes, short waves and long, in one window that holds shallows and deep water; a shore and a bar of dry ground | A deep-water solver everywhere, or one transform over land and water alike. Rejected by rings that slow and bunch toward the shallows, with the depth's wave speed as a diagnostic, and by the water beyond a bar of ground, which must stay at rest |
| **W5** Running water: where the map has a current, ripples, foam and floats travel with it | Currents to 3 m/s; a channel that narrows; a hand-made chart here, a solved one in `RIVERS` | A texture sliding over still water. Rejected by a float that must be carried, by foam born at a post standing in the current, and by tracked surface detail |
| **W6** One water: the same light, foam, query and controls on every body, and no seam where two meet | A channel leaving a lake and entering the sea; a swell running; the lake's level and the tide moved through their ranges; a mouth shallow enough for the depth to hold the swell; one craft crossing from one body to another | A renderer for each kind, or a blend drawn over two surfaces that do not meet. Rejected by the surface's height either side of the join, after its depth limit, under a swell and after a stage has moved, and by one query answering across it |
| **W7** Surf: a swell meets a shore as surf. Its lines turn to face the beach, close up and rise; the largest of a set break furthest out; a crest steepens, pitches forward and breaks into a white front that runs into a connected swash | Trade wind to gale with a swell of 6 s to 14 s; beaches of 1 in 30 to 1 in 5; swell square on and 60° off the beach; a headland and a lee shore; the tide through its range; from the sand at 2 m, from 40 m up and from 1 km off | An independent shore wave train, a wave that only fades, or a bore followed by a detached wet ribbon. Follow the incoming ridges into the break zone, then watch a breaking front lose height and feed the advancing waterline. A float must rise on the crest the viewer sees break |
| **W8** Scenery the camera cannot see: water mirrors what stands round it, the far shore, hills, trees and the craft, each joined to its foot at the waterline and blurring as the water roughens | Calm to a breeze on the lake and the pond, calm to a trade wind on the sea under the island; camera 1 m to 40 m up, looking down so the source is above the frame and panning so it leaves the side; two levels in one view; dawn to night | A trace of what is on screen, or a probe at the camera. Rejected by a view whose reflected hill is wholly off screen, and by a tree's reflection that must meet its trunk at the waterline, which a probe's parallax misses |
| **W9** Under water: the waterline crosses the lens; below it the water has its colour and murk and darkens with depth, the bed and hulls show through it, and the surface overhead shows the sky through a bright window with the deep mirrored round it | Every body; the lens from 0.1 m to 20 m under; calm to gale; half in, crossing both ways, and in the swash; looking up, level and down; dawn to night | A tint over the whole frame once the camera's centre is under. Rejected by a lens half under, where each pixel is judged alone, by the window's edge at 48.6° from the surface's normal, and by a panel under water whose light falls with the length of water in front of it once and not twice |
| **W10** Caustics: under a rippled surface the Sun draws a moving net of light on the bed, on hulls and on whatever else is under water. The net is fine and sharp in the shallows and wider and softer deeper, it travels with the waves, and it shows from above through clear shallows as it does from below | Every body; receivers from 0.1 m to 16 m under; glassy calm to a trade wind; the Sun from 10° up to overhead; the lake's water and the sea's | A played texture projected down the Sun's direction. Rejected by a glassy calm, where there is no net, by a net that is sharper on a receiver in the shallows than on one in the deep, with the model's contrast as a diagnostic, by the mean light over a patch, which focusing cannot change, and by a hull's shadow, which holds no net |
| **W11** Shafts: looking up toward the Sun from under water, beams of light stand in the water round its direction. They lean with the refracted Sun, never more than 48.6° from the vertical, sweep as the waves pass, and are missing beneath a hull, where the water is darker than beside it. Just under the surface with the Sun high the waves have not yet gathered the light, and the water round the Sun's direction carries a glow that shifts with the waves in the beams' place | Beams: the lens from 3 m to 20 m under with the Sun from 10° up to overhead, and from 1 m with the Sun 15° up or lower. The glow: the lens from 0.5 m to 1 m under a higher Sun. Between the two, what the same march gives. A breeze to a trade wind; the sea and the lake | Streaks blurred outward from the Sun's place on the screen. Rejected by beams that stand with the Sun's direction out of frame, by the dark water under a hull seen from the side, and by a calm, where the water's light is even |
| **W12** The camera follows the light down: the picture stays readable from the surface to the deep, deeper water is darker by a share and never black, and crossing the surface makes no jump | The sea to 20 m under and the lake to its bed; dawn, noon and twilight; half in, and crossing both ways | An exposure metered from the sky, which leaves deep water black, or a gain taken from the picture, which pumps as pale sand comes into view. Rejected by the descent, and by the resolved exposure against the model's light at the lens |
| **W13** Thrown water: a hull under way throws spray from its bow and a rooster tail behind it, a breaking crest and a breaker's collapse throw spray that the wind carries, and what drops in raises a splash. The water falls back, and marks the surface where it lands | The craft from 3 m/s to 15 m/s, turning, stopping and starting again; a breeze to a gale; a dropped stone and a dropped float; from the deck at 2 m and the chase at 18 m; noon and low Sun | A sprite fixed to the bow, or a mist drawn over the screen. Rejected by spray that grows with speed and ends when the craft stops, that leaves the hull with the water's own velocity and then drifts with the wind, and that is lit by the same Sun and sky as the foam beside it |
| **W14** Reflection by ray: where the device traces rays, water reflects the scene round it by ray. Rough water carries a stretched, broken image of its bank, water at any number of levels reflects scenery the camera cannot see, and what moves is reflected where it is now | Calm to a trade wind; a lake, a channel and a pond at three levels in one view; the craft under way with its source off screen; dawn to night; the Apple recipe on a Mac that traces rays, which this M3 Max is | A mirror view laid on rough water, which is exact only on flat water and serves two levels, or the screen's trace. Rejected by a third level in view, by a craft reflected while it is off screen, and by a bank's reflection in a breeze, which must stretch toward the viewer and break up with the waves and not only blur |
| **W15** Quality a person chooses: the water at a preset from Low to Ultra. Every preset is the same water with more or less detail, floated on alike, and Ultra withholds nothing this design describes | The four presets in every view above; a change of preset under way; both Mac recipes and Chrome | A preset that changes the sea a float rides, or a cut that removes a look from every machine. Rejected by query answers that are equal at every preset, and by Ultra, which holds every look at its authored quality whatever it costs |

## Research and selection

What each source was read for, and how far. The sea's sources come first, as the sea design of 13 and 14 November
read them; the sources for water as a whole follow.

- **Sea of Thieves** ([SIGGRAPH 2018 talk abstract](https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf),
  both pages read). Its ocean is Tessendorf's FFT. Foam is born at wave peaks and around objects that cut the
  surface, found by depth comparison in a camera-centred window, and the foam buffer is blurred with feedback so
  it disperses. Colour blends deep and sub-surface colours by view, Sun and a wave-peak mask. It has no dispersive
  wake solver. So the bar's wake is a foam trail, and S3 asks for more than the bar; S4's hull foam and dispersal
  are the bar's own.
- **eWave** ([Tessendorf 2014](https://jtessen.people.clemson.edu/reports/papers_files/ewavealgorithm.pdf), pages
  1 to 6 read). Height `h` and surface potential `φ` advance per wavenumber by an exact rotation, equations 19 and
  20: `h' = cos(ωΔt) h + (k/ω) sin(ωΔt) φ`, `φ' = cos(ωΔt) φ − (g/ω) sin(ωΔt) h`, with `ω = √(gk)`. For free propagation
  it is exact for any `Δt` and unconditionally stable, and the FFT form needs a periodic domain. Equations 21 to
  27 state the same step as a convolution in space, so the transform reaches across a whole window, land and
  water alike. The paper's exactness covers deep water and free propagation. It does not cover what this design
  adds: a source, an absorbing border, a bed and dry ground. [Interaction waves](#interaction-waves) states the
  finite-depth update and says how far each holds.
- **Whitecaps** ([Dupuy and Bruneton 2012](https://liris.cnrs.fr/Documents/Liris-5812.pdf), read whole). Breaking
  is where the Jacobian of the horizontal displacement falls below a threshold. Coverage inside a pixel is
  `½ + ½ erf((ε − μ)/(√2 σ))` from the Jacobian's filtered mean and variance, so distant whitecaps average
  correctly from mipmaps. The authors name its limit: no persistence after a wave has broken.
- **Ship wakes** (Rabaud and Moisy 2013, [abstract only](https://arxiv.org/abs/1304.2653)). The wake's bright ridge
  sits at Kelvin's 19.47° at low hull Froude number and narrows roughly as 1/Fr above about 0.5.
- **Unity's HDRP water system** ([simulation](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/water-water-system-simulation.html)
  and [quality](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/water-quality-and-performance-decisions.html)
  pages, as summarised by search; not read in full). An ocean is the sum of three periodic FFT bands, two of swell
  and one of ripples. Scripts that float things read a second copy of the simulation run on the CPU, at half or
  full resolution. It simulates the deformed plane only, with no wake solver.
- **Crest** ([ocean simulation page, 4.11](https://crest.readthedocs.io/en/4.11/user/ocean-simulation.html), read
  whole). Wave components are drawn into camera-centred levels of detail that the surface samples. Its dynamic
  waves run a separate simulation in each level, whose wave speed comes from a gravity multiplier and a Courant
  number. Foam is deposited where waves pinch and in shallows, and fades at a set rate.
- **Crest's system notes** ([4.23](https://crest.readthedocs.io/en/4.23.0/user/system-notes.html), as summarised
  by fetch). Its shape lives in "cascaded textures that are centered at the viewer". Each vertex is snapped to a
  stable grid, samples the levels and is displaced, and the data "is carried with the waves away from its rest
  position". The fragment shader combines a normal map with normals computed from the displacement texture.
  Evidence that the drawn surface reads displacement forward at the rest place.
- **Ocean lighting from geometry to BRDF** ([Bruneton, Neyret and Holzschuch 2010](https://artis.inrialpes.fr/Publications/2010/BNH10/index.php),
  abstract and a lecture summary read; the paper itself not read). Waves from kilometres to millimetres are geometry
  near the viewer, then normals, then a BRDF of the slope distribution toward the horizon, with seamless
  transitions between them. LEAN mapping (Olano and Baker 2010, from memory) keeps the mean slope and the slopes'
  second moments in mips. These are linear, so any texture filter averages them correctly, anisotropic filtering
  included.
- **Broadsides**, as what was tried. Its accepted calm and trade-wind sea (W1), its wake and query work packages WP1
  and WP2, and the foam spike's five changes with blind verdicts are evidence that mechanisms of this kind make
  their cues. Its timings are evidence of where cost went: a fused full-rate surface shader at about 2.35 ns a
  pixel, a whole-scene copy, a full-screen reflection trace of about 3 ms, and world work regrouped per draw. Four
  cascades cost it about 0.5 ms an evaluation on this Mac.
- **Not read for the sea design:** the Atlas GDC 2019 slides (over the fetch limit, twice), Crest's source, and
  Horvath 2015 on directional spectra. A search for ocean or wake work published in 2024 to 2026 found none that
  supersedes the sources above. Nothing below rests on what was not read.
- **Unreal Engine's water system** ([overview](https://dev.epicgames.com/documentation/en-us/unreal-engine/water-system-in-unreal-engine)
  and [meshing](https://dev.epicgames.com/documentation/en-us/unreal-engine/water-meshing-system-and-surface-rendering-in-unreal-engine)
  pages, as summarised by fetch). Rivers, lakes and oceans are bodies authored on the landscape, and "because all
  Water Bodies use the same mesh to render water surfaces, they blend seamlessly together"; one shading model
  serves all of them. Evidence for one surface and one optics over data that says where each body is.
- **Unity's HDRP water** ([simulation](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/water-water-system-simulation.html)
  and [masking](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/water-decals-and-masking-in-the-water-system.html)
  pages, as summarised by fetch). An ocean or lake has three wave bands, a river two and a pool one, and a mask
  texture attenuates each band separately. Evidence for giving each body a gain on each layer of one wave field.
- **Crest 5** ([water bodies](https://docs.crest.waveharmonic.com/Manual/Basics/WaterBodies.html),
  [shallows](https://docs.crest.waveharmonic.com/Manual/Simulation/ShallowsAndShorelines.html) and
  [shallow water](https://docs.crest.waveharmonic.com/Packages/ShallowWater/Manual.html) pages, as summarised by
  fetch). One global surface whose level an input raises for a lake; flow as an input; waves damped where the
  depth is under half their wavelength, from a bed height field. Its live shallow-water simulation "can be
  difficult to control and thus expectations should be tempered", and its streams "may not reach their end".
- **Horizon Forbidden West** ([Malan, SIGGRAPH 2022 course notes](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf),
  text of pages 1 to 4 and 25 to 36 read). Breaking waves, standing waves round rocks and waterfall impacts are
  offline simulations baked and instanced; "the core of the water system is baking offline sims for runtime use".
- **LightSpeed's Photon water** ([GDC 2023 session page](https://www.gdcvault.com/play/1028829/Advanced-Graphics-Summit-Open-World),
  abstract only). One system that pre-computes water data (height, velocity and foam) from physical equations and
  can update the same data while the game runs. Evidence for prepared flow and a live solver sharing one map.
- **Jeschke and Wojtan 2023** ([project page](https://visualcomputing.ist.ac.at/publications/2023/GSWSDSW/), as
  summarised by search; the older [dynamics design](../../design/modules/WATER-DYNAMICS.md) read it in full). A
  height field split into a bulk flow under the shallow-water equations and surface waves under Airy theory, the
  waves computed at a few depths and blended. This design takes the same split, with the bulk prepared. A search
  for a real-time successor published in 2024 to 2026 found none.
- **Thornton and Guza 1983**, from memory of the result and not re-read: in a saturated surf zone the
  root-mean-square wave height is about 0.42 of the depth, so the significant height is about 0.6 of it.
- **Stockdon et al. 2006**, from memory of the result and not re-read: on a natural beach the waterline's run-up
  is a set-up of the mean level plus a swash about it, each a fraction of the offshore wave height that grows
  with the beach's slope; on a slope of 1 in 10 the swash is of the order of half the wave height. Read for the
  size of the swash, which this design keeps below that figure.
- **Hasselmann et al. 1973 (JONSWAP)**, the fetch-limited growth relations, from memory and reproduced in part I.
- **Vlachos 2010**, [Water Flow in Portal 2](https://www.advances.realtimerendering.com/s2010/Vlachos-Waterflow(SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course).pdf),
  as summarised by search: detail is carried along a flow field by two samples half a period apart, cross-faded.
- **Lagarde 2013**, [Water drop 2b](https://seblagarde.wordpress.com/2013/01/03/water-drop-2b-dynamic-rain-and-its-effects/),
  as summarised by fetch: wet level, flood levels that rise with rain and fall slowly, puddles from a height map.
  Read for `PUDDLES`' brief.
- **The older Thrum water designs** ([commission](../../design/modules/WATER.md),
  [dynamics](../../design/modules/WATER-DYNAMICS.md), [appearance](../../design/modules/WATER-APPEARANCE.md),
  [optics](../../design/modules/WATER-OPTICS.md), [integration](../../design/modules/WATER-INTEGRATION.md)), read
  whole except the last, which was skimmed. Their coverage list (WAT-01 to WAT-10) and their rejection cases are
  carried into the cues and items here. Their mechanisms were never built or run.
- **Not read for this design:** the Far Cry 5 water talk (GDC 2018; no slides found), Uncharted 4's rapids talk,
  Fluid Flux's documentation beyond its feature list, and Barnes et al. 2014 on depression filling. Nothing in
  this module rests on them; `RIVERS` and `PUDDLES` read what their own mechanisms need.

Read for the revision of 14 November, for surf, mirrored scenery and the view from under water:

- **Horizon Forbidden West**, the same course notes, pages 4 to 18 read as extracted text. A breaking wave is
  "a single animated wave cross section": one deformation of a flat surface, baked as a texture over the place
  across the wave and an animation parameter, and applied along wavefronts. The fronts, and where along them
  the parameter passes the point of breaking, are curves artists draw; the cross section began as a Houdini
  simulation and ended as "a hand-animated curve". It stretches the surface by "a factor of 2 or 3 or more",
  so it "needs some really fine tessellation around the wavefronts". Taken from it: a breaker is one section,
  as data, driven by one parameter. Not taken: fronts drawn by hand, apart from the sea's own waves.
- **Linear wave theory over a bed**, from memory of the standard results and reproduced in parts N and O: a
  wave keeps its frequency, so its wavenumber follows `ω² = g k tanh(k d)`; its crests turn by Snell's law;
  its height follows the group velocity (Green's law in the shallows); and a single wave breaks where its
  height nears 0.78 of the depth (McCowan). Komar and Gaughan's breaker height, `0.56 H₀ (H₀/L₀)^(−1/5)`, is
  the published figure part O is held against. Ruessink et al. 2012 (title and abstract, by search) fit the
  skewness and asymmetry of nearshore waves to the Ursell number from 30,000 field records, and advise
  against their fit on slopes steeper than 1 in 30: read for the order in which a wave's shape changes, not
  for coefficients.
- **A pointwise shore transform in a game engine** ([OloEngine, pull request 1041](https://github.com/drsnuggles8/OloEngineBase/pull/1041),
  as summarised by fetch). Gerstner waves take the local depth's wavenumber, Snell's turn and Green's law at
  each point, and break by a cap on height. Its author states the limit: evaluated pointwise and not along
  rays, "individual crest positions drift", and its FFT waves do not turn at all. Evidence that phase has to
  be an integral along the wave's path, which is why the lag here is solved over the bed.
- **Live shore solvers** (the [Celeris](https://arxiv.org/abs/1611.05984) Boussinesq solver and its WebGPU
  port, a Godot shallow-water add-on and a three.js shoreline demo, each from its page or abstract). Real-time
  depth-averaged solvers shoal, break as bores and run up a beach on grids of about a thousand cells a side.
  Celeris itself is GPL and is not read as code.
- **Planar reflection in shipped engines.** [GTA V, Courrèges's frame study](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/)
  (as summarised by fetch): the scene is drawn again, in about 650 draw calls, into a 240×120 texture flipped
  to serve as the water's reflection, beside an environment cube of scenery only. [Unreal's planar
  reflections](https://dev.epicgames.com/documentation/en-us/unreal-engine/planar-reflections-in-unreal-engine)
  (as summarised by fetch): the level is drawn again from the mirrored direction; its cost follows the
  scene's complexity and not the reflection's resolution; it "can reflect off-screen objects" where
  screen-space reflection leaks at the edges; a capture is cut down by a lower resolution, a shorter view
  distance and a coarser level of detail, and widened by extra field of view where normals push samples past
  its edge. Red Dead Redemption 2 has a water-reflection quality setting apart from its screen-space one;
  no frame study of it was found.
- **Ray query in wgpu** ([tracking issue 6762](https://github.com/gfx-rs/wgpu/issues/6762) and
  [pull request 10289](https://github.com/gfx-rs/wgpu/pull/10289), as summarised by search). Acceleration
  structures and ray queries run on Metal as an experimental feature from wgpu 29, with open synchronisation
  defects, and are not in the WebGPU standard. So ray-traced reflection cannot be the portable method, and is
  a candidate for the Apple recipe later.
- **Under water in shipped systems.** [Crest](https://crest.readthedocs.io/en/4.23.0/user/underwater.html)
  (as summarised by fetch) draws a full-screen effect after transparent geometry, the surface two-sided, a
  meniscus line where the lens meets the water, and fog from the opaque depth, so anything transparent takes
  too much of it. [HDRP](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/water-underwater-view.html)
  (as summarised by fetch) applies an analytic absorption full-screen and draws a boundary at the water line.
  Neither page says how a pixel is found to be under water or how the underside is lit; this design derives
  both.
- **Not read for the revision:** a frame study of Red Dead Redemption 2 or Sea of Thieves, Abreu et al. 2010
  on a waveform with a given skewness and asymmetry, Jeschke and Wojtan's 2018 wavelets beyond their
  abstract, and any shipped game's surf other than Horizon's. A search for surf talks at GDC or SIGGRAPH in
  2024 and 2025 found none.

Read for the second revision of 14 November, for light under water:

- **Caustics from the simulated surface.** [HDRP](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/water-caustics-in-the-water-system.html)
  (as summarised by fetch) computes caustics from one band of its wave simulation, the ripples by default,
  into a buffer at a resolution it names, and projects them at one "virtual plane distance" that the author
  raises "until the caustics look right". They do not fall on things above the water or on transparent
  things, and they ignore current maps. The page does not say whether a shadow holds them or whether the
  water's volume shows them. Taken: the net is computed from the waves. Not taken: one plane for every depth.
- **A played texture.** [Crest 4.23](https://crest.readthedocs.io/en/4.23.0/user/water-appearance.html) (as
  summarised by fetch) projects a caustics texture with a scale, a strength, a focal depth, a depth of field
  and a distortion texture. Its underwater section has no shafts and says nothing of exposure.
- **Carrying the surface's light down.** Evan Wallace's WebGL Water (2011) and
  [his write-up of 2016](https://medium.com/@evanwallace/rendering-realtime-caustics-in-webgl-2a99a29a0b2c),
  which refused a fetch and was read as a search summary, with Renou's 2020 extension: a mesh of the surface
  is moved along its refracted rays, and brightness is the ratio of a triangle's area before to its area
  after, so light spread out dims and light gathered brightens. This is the mechanism selected, on a ladder
  of depths.
- **Shafts from the same pattern.** CryEngine 2 (Sousa, GDC 2008, by search summary): underwater god rays
  were "essentially the same procedural caustics shader, based on the sun's direction". NVIDIA's ray-traced
  water caustics (Gruen, GDC 2019, session abstract by search) trace surface caustics and volumetric
  caustics with shadows. Evidence that the net, the beams and the shadows in them are one light; its method
  is not portable.
- **Exposure under water.** No shipped system's account was found. Unreal's forums (by search summary)
  handle it with a post-process volume that narrows the auto-exposure range. Thrum's meter is a physical
  incident meter ([C07](../../design/CONTRACTS.md)), so the first-principles answer is the light at the lens.
- **From memory, not re-read:** Cox and Munk's mean square slope, `0.003 + 0.00512 U`, which part R's
  surface uses; and Petzold's phase function for sea water, whose mean cosine is about 0.92.
- **Not read for the second revision:** how Sea of Thieves or Subnautica draw their caustics and shafts (no
  talk or frame study was found), Wallace's article itself, and any measurement of caustic contrast in the
  sea. Part R's reference is this design's own ray count.

Reproductions A to G were run for the sea design and are kept with their output in
[the sea's evidence folder](../../../.orchestrate/evidence/SEA/design-proof/). Parts H to M were run for this design and are in
[this module's](../../../.orchestrate/evidence/WATERS/design-proof/): H the interaction step at depth, I shelter, J dry ground,
K joins, L the swash and M foam in the swash. Parts N to Q were run for the revision and are in
`surf_view_proof.py` there: N the shore transform, O breaking, P the mirror lookup and Q light under water. Parts R to T were run for the second revision and are in
`under_light_proof.py` there: R caustics, S shafts and T the meter. Part S3, shafts by the lens's depth, was run on
27 November for WP16's stop and is in `shallow_shafts_proof.py` there; `shaft_stations_by_water.py` there runs it again
in the water the example draws, for [WP26](#beams-in-shallow-water-wp26). Two design reviews of 14 November are kept in
[the evidence folder](../../../.orchestrate/evidence/WATERS/), each with its own reproduction. After the first, H was run again
and J to L added. The second found a step at a shallow mouth and no carriage for foam up a beach: K now
assembles the surface after its depth limit and reproduces that review's case, and M was added.
[Check that it can work](#check-that-it-can-work) reports them.

### Judged from first principles

Every choice this design inherited, from the sea design, the water decision or the older water designs, judged
against the users and cues above. "Keep" means it would be chosen again with the earlier work out of the room.

| Inherited choice | Verdict | Why |
|---|---|---|
| A module for the open sea, with inland water left to designs nobody builds | **Change** | The sea is the one body with no bed, no shore, no current and one level. A surface, optics, foam and query built for it alone assume all four, and the rest of water is where each fails. One system is designed here, and the sea is its first body |
| The wave model and its GPU fields (`SEA` WP1 and WP2) | **Keep**, as built | Wind waves are one field for the world, with their own oracle. Every body reads them, and nothing in them depends on where water lies |
| One level, the sea's, everywhere below the horizon | **Change** | Water lies at many levels. A map says where, and the surface is drawn body by body |
| Inland water as a live generalised shallow-water solver on the GPU (the water decision and the dynamics design) | **Change**: flow is prepared once | A river is steady nearly always. A prepared flow is the same on every machine and readable by a CPU, costs nothing in the frame and exists far from the camera; live solvers are hard to keep stable and to make reach their end. The solver's split is kept: a bulk in the map, waves on it. Whether floods ever move is [open for the owner](PLAN.md#open-for-the-human) |
| Bodies read the GPU through one batched query, one to two ticks late | **Keep**, for all water | Interaction waves exist nowhere else. The answer gains the body of water, its depth and its current |
| The wake: eWave on two body-following windows with complementary bands, deep water only | **Keep**, with the depth and with regions | The step is a rotation for each wave vector on any uniform depth, once the depth is in its coefficients as well as its frequency. A bed that varies is met by a ladder of depths blended per cell, which is Jeschke and Wojtan's own device, and land by solving each connected region of water alone (parts H and J). On deep open water it is unchanged |
| A wake source that is the body's own reaction force | **Keep** | Physical, with no gain to tune. Impulses a game posts join it, for a dropped stone |
| Foam as four transported stocks, born only from booked causes | **Keep**, with more causes | The stocks and their chain are the same on any water. Shallows, a current meeting a post and, later, a river's loss of height are causes of the same kind |
| Reflection and refraction of registered bodies only; the scene is never copied | **Change** | True of an open sea, which is thick and empty. In a lake the bed is what a viewer sees in the shallows and the far shore is the reflection. The copy is kept regional: nothing on an open sea, the screen where shallow or mirror-still water fills it |
| Water reflects only what is on screen; no module plans the probe that the rest needs (this design's first version) | **Change**, on the owner's words | A lake under a hill is a mirror of the hill, and the camera looks down at it with the hill above the frame. A screen trace has nothing to read there. The scene is drawn again from the camera's mirror image, by [a new module](#what-waters-asks-of-other-modules), and the water reads that |
| The camera stays above the water (the sea brief, and this design's first version) | **Change**, on the owner's words | A camera that follows a craft, a swimmer or a wave goes under. The surface is drawn from both sides and the water between the lens and what it sees is composed as a medium |
| Waves fade at a shore and do not shoal, turn or plunge; surf is not planned (this design's first version) | **Change**, on the owner's words | The first version held that a height field cannot overturn and that shipped surf is baked. Both are true and neither stops it: the long waves are few and analytic, so each can carry a phase solved over the bed, and a displaced sheet can lean past the vertical. The depth limit and the swash are kept: they are the surf zone's own energy law |
| Under water without caustics or shafts of light, on an exposure metered from the sky (this design's first revision) | **Change**, on the bar the owner set | Each is what a viewer of a shipped game expects on going under, and leaving them out made risk 24, deep water that is black, a declared defect. The waves the surface is drawn from already hold the net: it is their focusing of the Sun |
| One sea, all of it or none; then capabilities a scene leaves out | **Keep** the capabilities | A sunset demo and a puddle need neither wake, foam nor query |
| Rigid bodies integrated by the game | **Keep** | Thrum has no physics owner, and the engine must hold no hull |
| Whitewater, optics and dynamics as separate providers with packets, charts, ray-traced regional optics and a work ledger (the older appearance, optics and integration designs) | **Not selected** | They specify a larger product than any cue here asks for, none was run, and their costs were never counted against a frame. Their rejection cases are kept as items |

### What Broadsides offers

Broadsides code, shaders and assets may be copied into this repository and used as they are, wherever they
implement a mechanism of this design as this design states it. Where they implement something else they are
reading matter. The builder of each work package judges fit file by file. Paths are in the Broadsides repository at
`ae8c1ebb7` unless a commit is given, and nothing there is ever changed. The wave kernels are listed in
[the sea's design](../SEA/DESIGN.md#what-broadsides-offers).

| Mechanism here | Where Broadsides has it | Expected fit |
|---|---|---|
| The eWave step: height and potential as one complex field, the exact turn, a source carried through the step, a damped border | `crates/render/bw_render_water/shaders/ocean_wake.wesl` and its CPU twin `crates/sim/bw_water/src/wake/grid.rs` | Close for one deep level. The two banded levels, the finite-depth update, the depth ladder, the regions and the step of several ticks are this design's |
| The batched query and its ring | `shaders/body_query.wesl`, `body_sea_query.wesl`; `crates/sim/bw_water/src/ocean/query.rs` | The kernels may fit; the mailbox and packing are written for Thrum's tick page |
| Foam stocks, deposition, transport and the stochastic pattern sampler | At `2e5f47184`: `crates/gpu/bw_gpu/shaders/lib/sea_foam.wesl`, `foam_pattern.wesl`, `whitewater_medium.wesl`; `crates/render/bw_render_water/shaders/ocean_foam.wesl`, `ocean_deposition.wesl` | The two changes the spike passed are here. Check each rule against [whitewater](#whitewater) before copying |
| The ranked foam pattern | At `2e5f47184`: `assets/textures/water-foam/ranked.png` (Git LFS) and its recipe in `factory/materials/water-foam/` | Usable as the example's pattern. It derives from Crest's foam texture under the MIT licence, and that notice comes with it |
| Hydrostatics, hull stations, a hull | `crates/sim/bw_water/src/hull/`, `body.rs`; Broadsides' ship assets | Game-side code and content for `examples/water` |
| Water optics: Fresnel, in-scatter, the microfacet Sun | Functions in `shaders/ocean_surface.wesl`, `ocean_volume.wesl` | Take functions. The pass they sit in is where the 21 ms went and is not copied |
| Lake, coast and shallow-water code; sky, exposure, temporal AA, the Bevy host, `RenderModule`, `pass_list`, `TargetPool`, frame packets | | Not used. The inland code was never accepted, and Thrum has one owner for each of the rest |

Broadsides shaders are WESL and Thrum's are WGSL, so a copied shader has its imports resolved into Thrum's
modules; its algorithm is left as it is. [The handoff](#proof-and-builder-handoff) says how a copy is recorded.

### The interaction operator, decided against the cues

| Candidate | Verdict |
|---|---|
| A wake decal or foam trail only (the bar's own) | Fails S3: nothing lifts a float |
| Constant-speed wave equation on a grid, as in Crest's dynamic waves | Fails S3. In the reproduction its ridge follows the Mach angle, 42° at 3 m/s and 17° at 6 m/s, and it has no transverse wave train |
| Steady Kelvin pattern evaluated per body | Fails S3: it has no memory, so it cannot persist through a stop or a turn |
| Wave packets or wavelets (Jeschke and Wojtan 2017, 2018) | Correct dispersion, but cost grows with packets and a rasterised field is still needed for the surface and the query. Not selected |
| Generalised shallow water with dispersive waves (Jeschke and Wojtan 2023) | Its split of a bulk flow from the waves on it is this design's, and so is its blend of a few depths. Run whole and live, it pays every tick for a bulk that does not change, and its stability on a shore was never qualified here. Not selected |
| **eWave on body-following periodic windows, two levels with complementary bands** | **Selected.** Exact dispersion at any speed on uniform depth, a few FFTs a tick, and stable at any step. Its transform is global, so by itself it knows neither a bed that varies nor land; [interaction waves](#interaction-waves) says how it takes a bed, a shore, dry ground and a current, and what each costs in accuracy |

Two levels, because one 256² window cannot both resolve a 0.5 m ripple at the hull and hold a 25 m transverse
wave: a 64 m window of 0.25 m cells does the first and a 512 m window of 2 m cells the second. Two overlapping
periodic levels can only avoid carrying one wave twice if each owns a band of wavenumbers, and the reproduction
shows what happens otherwise: two full-band levels summed are wrong by 69% of the field's RMS height, against 2.2%
with the split.

**What would change these selections.** A cost record that shows a representation to be wrong, and not merely
untuned, reopens it through a proposal in the log ([cost account](#cost-account)). A cue of `RIVERS` or `PUDDLES`
that a seam here cannot carry reopens that seam in [the module list](../ARCHITECTURE.md#water-as-one-system).
Neither stops the work packages after it.

### Surf, mirrored scenery and the lens, decided against the cues

| Cue | Candidate | Verdict |
|---|---|---|
| W7 | Waves that only fade under the depth limit | Fails: nothing turns, closes up, rises or breaks |
| W7 | A wave train drawn along the shore's distance field | Fails: it is a second sea. The crest that breaks is not the swell's, a float cannot be told which to ride, and its sets are not the wind's |
| W7 | The local depth's wavenumber and Snell's turn applied at each point (OloEngine) | Fails: phase is not an integral, so crests drift and tear |
| W7 | Baked simulations placed along drawn fronts (Horizon Forbidden West) | The look to beat. Not selected: the fronts are authored for each beach, apart from the sea state, the tide and the query, and the bake needs an offline fluid pipeline this project does not have. Its one-section breaker is taken |
| W7 | A live Boussinesq or shallow-water window fed by the wave field | Does shoal, break and run up. Not selected: a second solver whose state must agree with the analytic field at its border, a time step bound to the cell size through every hitch, no far surf outside its window, and the control problems Crest reports. It remains the route if the selected one cannot meet W7 |
| W7 | **Each long wave carries a phase lag solved over the bed. The crest takes a breaker section by its breaking index and feeds a bounded swash profile** | **Selected.** The swell's own crests turn, close up, rise and break. A localized deformation dissipates the bore and the same incoming swell moves one wet edge. CPU and GPU evaluate the same sheet |
| W8 | A screen-space trace of the scene (this design's first version) | Fails by construction when the source is off screen. Kept for water that has no mirror view |
| W8 | A cube probe drawn round the camera, with or without parallax correction | Fails the waterline: a probe is right at one point, so a reflection parts from its foot by the probe's distance from the surface point. Six faces cost more than one mirror |
| W8 | Ray query against the scene's geometry | Right in principle. Not portable: experimental on Metal in wgpu and absent from WebGPU. A later provider for the Apple recipe, promoted by a measured win |
| W8 | **A mirror view: the scene drawn again from the camera's mirror image in the water's plane, read with its depth** | **Selected.** Exact on flat water for everything above the plane, on screen or off; what Unreal and GTA V ship; one more view, whose cost its owner controls |
| W9 | A tint and fog once the camera's centre is under | Fails a lens half under |
| W9 | **A per-pixel lens test against the surface's own function, the surface drawn two-sided, and the water composed as a medium from the gather** | **Selected** |
| W10 | A played caustic texture projected along the Sun (Crest; the bar's own, as far as is known) | Fails: the same net in a calm and in a gale, a repeat, and a brightness that is not the light's |
| W10 | One map made at one depth and read at every depth (HDRP) | Fails the range. A map made at 1 m and read at 0.25 m has nearly three times the contrast of the net there, and read at 4 m and 16 m it correlates 0.30 and 0.07 with the net there (part R5) |
| W10 | A backward lookup: from the receiver, one sheet's brightness from the surface's curvature above it | Fails past the first focus, where sheets cross and the net's bright lines are. It does not conserve light (a mean of 1.30 at 1 m) and correlates 0.29 there (part R5) |
| W10 | Rays traced from the Sun through the surface (NVIDIA) | Right. Not portable |
| W10 | **The surface's light carried down its refracted rays onto a ladder of depths, each cell spread over where it lands** | **Selected.** It conserves light by construction, crossing sheets add, it is made from the waves the surface is drawn from, and it is what Wallace's and HDRP's methods do at one depth |
| W10 | For the net on the hull and a sunk float, where WP16's field gave moving light that did not join into a net (its stop of 27 November, after three looks) | [WP26 diagnostic and WP27 spike](#the-net-on-the-hull-and-a-sunk-float) |
| W10 | For the net on the lake's and the sea's beds, where WP16's field gave moving patches and streaks that did not join, while the pond's and the beach's shallows carry a net (its second stop of 27 November, after three looks) | [WP27 receiver spike](#the-net-on-the-deeper-beds) |
| W11 | Streaks blurred outward from the Sun's place on screen | Fails with the Sun out of frame, and knows nothing of a hull |
| W11 | For beams from 1 m under a high Sun, where the march gives a glow (WP16's stop of 27 November): streaks drawn over the march, a field sharpened for the shafts alone, or a finer grid for the ripples under 7 cm | None taken. The water has no beams there to draw (part S3), so the first two paint a light the net on the bed does not have, and the second makes two fields of one light. A finer grid adds draws to a field [risk 25](#risks) already watches, for streaks seen through a metre of water that hides a quarter of the surface behind it |
| W11 | For beams from 3 m under the lake at noon and from 1 m under the sea with the Sun 15° up, where WP16's march gave rays merged into a glow in the example's water (its stop of 27 November, after six looks) | [WP26 study and WP27 shaft diagnosis](#beams-in-shallow-water-wp26) |
| W11 | For the dark water beside the keel, where WP16's signed march takes the hull's shadow out of the water and the eye finds no darker water next to lit water (its second stop of 27 November) | [WP26 study and WP27 keel diagnosis](#dark-water-beside-the-keel) |
| W11 | The water as a medium in `ATMOSPHERE`'s view volume | Not selected. C08 gives water a declared boundary and this design composes the water's segments in its own pass; the volume's Sun path is straight where the water's bends at the surface; and a lens half under would put two media in one volume |
| W11 | **The beam's once-scattered light, marched through the caustic field and the scene's Sun visibility in the water's own composition** | **Selected** |
| W12 | A meter on the rendered picture | Not selected: V4's meter is a physical incident meter, and a picture meter pumps |
| W12 | **The incident meter reads the light at the lens: the game gives its camera the water's factor there** | **Selected** |

## Mechanisms

### One water in four parts

| Part | What it is | Its state | Who writes it |
|---|---|---|---|
| The map | Where water lies and how it moves in bulk: for any point, the body of water there, its level, the bed, the depth and the current | Content, prepared before the frame, with one number a body that a game moves: its stage | The game's declarations and bed; `RIVERS`' solver for charts |
| Waves | What rides on the bulk: the wind's wave field at each body's gains, carried by its current, and the interaction waves bodies and impacts raise | The field is a function of time (`SEA`); interaction waves are state | `SEA`; this module |
| Material | What the water carries: foam and submerged air | State, moved by the map's current | This module |
| Optics | One equation from the surface to the eye | None | This module |

This is the split Jeschke and Wojtan's solver makes inside one time step, bulk flow under the shallow-water
equations and waves under Airy theory, taken apart so that the bulk can be prepared. Every reader of water (a
vertex, a pixel, a force query, a foam birth) asks the map first and adds the waves at that place. A body of water
is a row of data for the four parts and never a renderer of its own, which is what keeps water one system as
kinds are added.

### The water map

**Bodies.** A game declares its water as bodies of three kinds, over a bed.

| Kind | Declared by | Its water |
|---|---|---|
| Sea | A level | Everywhere the bed lies below the level, and everywhere beyond the bed's extent. Unbounded |
| Basin | A seed point and a level | The connected hollow around the seed where the bed lies below the level. A lake, a pond, a pool, a canal, a puddle. A second hollow beyond a ridge stays dry until the level passes the ridge |
| Chart | A grid of level and current over a rectangle, with the loss of height in the flow, a footprint, and its ends: where it leaves one body and enters another | Where its level lies above the bed, inside its footprint. A river or a stream, written by `RIVERS`' solver; in this module a hand-made channel |

**The bed** is a height grid with a declared cell size, given by the game or built by `thrum-water-model` from
the triangles of the game's ground. Beyond the bed's extent the water has no bed in reach.

**One function answers for any world point**: the body there or none, its level, the bed, the depth (level less
bed), the current, and the body's gains. It is written once in `thrum-water-model` in f64 and once in WGSL, the
two are held to each other, and neither reads the camera. Where declarations overlap, a chart is taken over a
basin and a basin over the sea; two bodies of one kind that overlap are refused at preparation, by name.

**Joins: how connected bodies meet.** Taking one body over another says who owns a point. It does not make two
surfaces meet: a sea with a swell and a chart without one, or a lake raised a metre above a chart left as
prepared, would stand apart at the line between them. Still bodies never touch each other, so every join is an
end of a chart, and the join is made in the map, where every reader finds it.

- *Ends.* A chart declares a **source end** and a **mouth**: each is a stretch of its footprint's edge and the
  body it joins there. A spring has no source body, and a tributary's mouth joins another chart.
- *The mix.* Inside its footprint a chart's row (level, current, the four gains and the water type) is mixed
  toward the joined body's row by a weight. The prepared weight is 1 on the end's edge and falls smoothly, with
  no slope at either limit, to 0 a join length inside, a value of the chart (12 m for the example's channel). At
  the mouth the weight is also raised by **backwater**, measured from the receiving body's **reach**: its level
  plus the run-up a regular wave gives at the largest swash depth, which is 0.175 of the profile's margin height
  ([below](#waves-on-a-body-gains)). The weight is 1 wherever the reach stands at or above the chart's own
  level, and falls smoothly to 0 where the chart's own level is 0.25 m higher still. A rising tide therefore
  drowns the lower channel, which becomes the sea's water: the sea's level, its swell, and no current. And
  because a chart's banks stand above its own level, sand low enough for the sea's sheet to wash lies beside a
  stretch of channel that is already the sea's.
- *A reader takes nothing from a body but its row.* The level, the current, the gains and the water type are
  the row's. What follows from the gains, which is the swash depth, the wave support and so the depth limit, is
  the row's at the point too, and never a number kept for a body. The bed is the map's and the wave field is the
  world's. So the whole surface calculation has the same inputs wherever two rows agree.
- *What follows.* Where the weight is 1 the chart's row is the joined body's row. So the displaced surface after
  its depth limit, its normals, wet now, the foam's births and the query's answers are the same either side of
  the line, for any stage of either body, any sea state and any depth of water at the end. Swell enters a mouth
  and fades up the channel with the weight, and the swash on the channel's banks fades with it. The point's
  body stays the chart on its footprint.
- *Not a drawn blend.* The mix is the map's, in `thrum-water-model` and in WGSL alike, so it is the physical
  answer and the conformance model's too. Nothing is blended in the surface pass, and no reader sees a join the
  query does not (C04, C09).
- *A basin's fill stops at a chart's footprint*, so a lake does not pour down its own outlet.

**What preparation refuses.** Each body's stage has a declared range. Over those ranges, by name: a chart with a
cell on its footprint's edge whose neighbour outside is neither ground standing above the chart's level there nor
a joined body's water at weight 1; and a basin whose fill reaches the sea, another basin, the edge of the bed, or
a chart anywhere but across its end. So a chart's water is held by its banks, a lake's outlet lies where its
banks stand above its highest stage, a source never drops below its outlet's sill, and a chart reaches down to
its mouth's lowest level. A lagoon open to the sea is the sea. Two basins that would merge are refused here;
merging is [`PUDDLES`' question](#what-the-later-modules-build-on).

On a 200 m island with a channel from a lake to the sea, with the lake moved from −0.5 m to +1 m and the tide by
±1 m under a 0.5 m swell crest, taking one body over another with one stage a chart leaves steps of 0.5 m to
1.5 m between bodies and stands the channel 0.95 m over its banks at low tide. With joins the surface is the
same to four decimal places a millimetre either side of each end, and nowhere over a bank (part K).

The same holds after the depth limit, which is where a shallow end is decided. A swash depth kept once for each
body would leave a step there, because a chart's own waves hold no swell: 0.21 m at a mouth 0.25 m deep under a
0.5 m swell with no wind (the second design review's case), 0.07 m and 0.21 m at the island's mouth at mean and
low tide, and 0.013 m at a source's sill 0.05 m deep. With the swash depth taken from the row the step is none,
at every depth from 4 m to none and through both stages' ranges. Beside a mouth, on sand 2 cm above the
channel's own water, backwater measured from the sea's still level would leave the sea's sheet up to 0.10 m
from the chart's; measured from the reach it leaves none (part K).

Declared approximations of a join: the mix is linear in the weight; a chart keeps its prepared flow whatever
its source's stage, so the reach inside the source join steepens or flattens and the river below does not swell
(how a river answers its lake is `RIVERS`'); swell in a drowned mouth is held by the depth and not by the
channel's width; and the reach is one regular wave's, so where several layers crest together and climb a few
centimetres past it, a sheet's thin edge can lie beside a chart whose weight is short of 1 (0.94 or more in
part K's case), and beside a source end, which has no backwater, a lake's lap of a few centimetres can lie
beside the chart's own water.

**One water surface in a column.** The map holds one body at a point. Water above water is not planned
([plan](PLAN.md#open-for-the-human)).

**Stage.** Each body has a stage, in metres, which the game sets with the tick, inside the body's declared range,
and which is added to its level: the sea's tide, a lake's level, a puddle's fill. A stage set outside its range
is held at the range's end and counted. A basin's hollow is filled again from its seed when its stage moves, so
a shoreline travels up the ground and a neighbouring hollow floods only when the water reaches its sill. A
chart's stage raises its own level and leaves its current as prepared, a declared approximation; its ends follow
the bodies they join.

**Which chart rows a sample needs.** A chart reads its own row and the underlying rows of any bodies
it joins. The prepared map fixes those dependencies. A change of stage, wind, gains or wet area cannot
add a join. For a steady map with no joins the surface, query, surf cache and foam compile the same
map function with the join call omitted. The compiler can discard the 16 earlier rows (512 private bytes
per invocation in the general sampler). This saves work even over a lake with one body. The order of
selection, chart sampling, bank continuation and bed support are unchanged. A live river or any join
keeps the general sampler, as do the public declarations and independent map probes.

A drawn triangle knows the body slot it has to match. A caustic ray or receiver column has only a
position. Read the winning row and its body together there. That saves a second map search at up to
406,467 ray nodes and 262,144 column texels per update. A missing winner still has no ownership. Use
a safe table index when constructing its ignored row. The open sea and an isolated chart already know
their only possible owner. They use the existing surface sampler directly. The refraction, projection,
depth rungs, cadence, mean, blur, bed light and shafts all use the same samples as before.

**The shore margin.** Waves wash ground above the still waterline, so the map names a body on its still water
and on its **shore margin**: the ground that rises from its waterline to the profile's margin height above its
level, reached from the still water by a path that never descends. A hollow beyond a ridge is therefore never
in it. Depth there is negative. Where two margins meet, the ground is the body's whose level is higher. A
point on a margin takes its body's row from the water it rises from, so a chart's bank inside a join carries
the weight of the channel beside it. The
margin is content, as the fill is, and moves only with a stage. Three things are then distinct, and each reader
names the one it uses: **still water** (depth above zero), **wave support** (depth above minus the swash
depth there, [below](#waves-on-a-body-gains)), and **wet now** (the surface at this moment stands above the bed).
Wet now is the physical wet support that the surface, the optics, the query and the foam's births all use (C07).

**What the map is not.** It is not what a viewer sees of a shoreline: the visible waterline is where the drawn
surface meets the scene's own depth, to the pixel, and the map's cells never show. It holds no waves.

### Waves on a body: gains

The wind's waves are one field for the world, `SEA`'s: long waves of 20 m and more, and three cascades below
([its design](../SEA/DESIGN.md#one-field-two-layers-each-wave-carried-once)). The field is generated for the
scene's most exposed body. Every body takes each of the four layers at a gain between 0 and 1, and the surface, the
query and the foam's births all read the layers through the same gains.

- **Shelter.** A body's gains come from its fetch, which the game declares, and the wind: each is the square
  root of the energy a fetch-limited spectrum has in that layer's band over the energy the field's own spectrum
  has there, from `thrum-sea-model`. Part I, for a wind of 10 m/s over a sea 2.1 m high: a pond with 200 m of
  fetch takes 0, 0, 1 and 1 of the four layers and stands 0.07 m high; a lake with 1 km takes 0, 0.25, 1, 1; with
  5 km, 0, 0.76, 1, 1; with 50 km, 0.49, 1, 1, 1. A swell, which is part of the long waves, adds nothing to
  any body's own waves but the sea's: a basin's and a chart's own gains carry what the wind raises over their
  fetch and no more, so with a swell running and no wind their long-wave gain is zero. Where a long fetch does
  raise long waves they are the field's long components at that energy, a declared approximation. A chart
  takes the sea's long waves, swell among them, only through [its mouth's join](#the-water-map).
- **Shallows and the swash.** At any point each layer is held so that its significant height is at most 0.6 of
  the depth plus the **swash depth** there, longest layer first; 0.6 is the ratio of a saturated surf zone. The
  swash depth is the profile's swash ratio (0.7 in the first profile) times the significant height the point's
  row gives the field: each layer's energy this tick at the row's gain, before the limit. It is never more than
  the margin height, and nothing in a calm. It follows from the row and is not kept for a body: over a body away
  from a join the gains are one set and it is one value, and inside a join it follows the mix, so the limit and
  the wave support meet across an end as the row does. Above the still waterline the depth is negative and the
  same expression holds, up to where it reaches zero. At 1 m of depth a 2.1 m sea is held to 0.28 of its height by the depth alone (part I).
  With the depth alone the waves would end at the still waterline, and nothing could move it: an admissible
  wave's trough never bares the bed, and the map gives no water beyond. With the swash depth they keep a
  remainder there, and the displaced surface crosses the beach along a line that travels. For one regular wave
  the waterline runs up to 0.175 of the swash depth above the level and back to 0.27 of it below: 0.26 m up and
  0.40 m down in a 2.1 m sea, which is 6.7 m along a beach of 1 in 10; 3.1 m in a 1 m sea; 0.5 m on a lake with
  1 km of fetch; and it stands still when the swash depth is zero (part L). That is the set-up and swash a surf
  zone has, in the limiter's terms, and smaller than Stockdon's figure for such a beach. By itself it is not
  surf: nothing shoals, turns or overturns until [the next section](#surf-the-shore-transform-and-the-breaker)
  adds that. The power the limit takes from the waves is reported, and it is what foam is born
  from at a shore ([whitewater](#whitewater)).
- **Roughness from the flow** is a gain `RIVERS` adds to the shortest cascades where a chart's water runs fast
  and shallow. The seam is the same four numbers.

A gain multiplies a layer's displacement, slopes and rate of change, and its square multiplies the layer's slope
and Jacobian moments. The slope a changing gain itself adds is left out: gains change over many wavelengths
except on a steep shore, where waves are already small, and inside a mouth's join, where a 0.5 m swell fading
over 12 m is left out of the shading normal by under 4° while the geometry carries it. Under the gains alone
waves do not shoal, turn or shorten as water shallows.

### Live wind and swell (WP10)

**The sea field owns the transition.** One instance in `thrum-sea` publishes the forcing for the world's
prepared wave field. Its CPU-readable record contains the world epoch, timeline, effective tick, revision,
start and target powers and response time. A fixed world tick is its only writer. A caller can prepare a
target, commit it at an endpoint, and read the committed field at a specified time without a device.
`thrum-sea-model` supplies the spectrum and the power response. WATERS builds this in the two sea crates
under their existing handover. Fixed-spectrum callers start with equal endpoints and keep their current API.
The map owns fetch and stage, and the game owns the visitor's controls. Neither runs a second wave clock.

**From the panel or page to a tick.** The water example declares the controls once for both hosts. A live
slider edit, an applied parameter file and a preset all go through the typed controls model. After validation
of the whole edit, the game reads the resulting values together. A file keeps the model's per-key refusal
report and the previous value for each refused key. The example declares a text control, `wind.preset`,
with values `calm`, `breeze`, `trade`, `strong`, `gale` and `custom`. Startup, a preset click and a file
naming a preset resolve the same pair of scene route and preset name. A named preset supplies the five wind
and swell values in one edit, including zero swell in calm and breeze. A file can carry just the name
or include the matching five values. Resolve the name before applying explicit values, regardless of file
key order. Accepted physical overrides that differ from the named values select
`custom`. A physical edit without a name selects `custom` when it changes a forcing value, and a file can
select `custom` explicitly. Custom uses the physical controls and ordinary fetch shelter. Edits to stage,
Sun or overlay alone retain the selected target.

Use metres per second for wind, metres of significant height,
seconds for swell period and degrees of travel for both directions. Convert to the model's radians and
deep-water wavelength at this boundary. The scene declares the slider limits to contain all five settings.
Keep the existing `sea.stage`, `lake.stage` and `sky.solar_time` declarations and the latest-edit rule for
direct Sun controls. A wind preset changes only the wind and swell target.

Extend the accepted scene-edit path of `SkyGame` under [WATERS ruling 3](../ARCHITECTURE.md#seam-rulings-for-waters).
Carry a bounded snapshot of the game-declared control values and its revision alongside the accepted sky.
Collect it after sky validation, including water-only edits, and deliver it before the world's next fixed
update on the Mac, in Chrome and on capture/replay. When host edits merge, the newest complete snapshot
wins. Replaying the same revision is idempotent. Keep the single-number `with_render_control` caller working.
The host transports values and the existing controls model validates them. All water keys, preset expansion
and conversion to a physical request live in the example. Solar time drives the shared sky, and overlay
selection drives the water display. Stage values enter the tick's map. If an edit changes both stages and
forcing, publish its stages and the ready forcing together. A later stage-only edit reuses the work already
prepared or in flight for that forcing. Apply physical snapshots in order so an older completion can never
roll back a stage. A stage edit against the current forcing can take effect at the next tick.

**Preparation and commitment.** Build the target spectrum and the sheltered band energies for each distinct
fetch outside the frame and fixed-tick callbacks. In Chrome use a worker, with precomputed targets reusable
for the five presets. Keep one preparation in flight and coalesce later slider edits to the latest pending
snapshot. As each valid preparation finishes, it can advance the field on the next tick while the latest
target prepares. This lets the sea build during a continuous drag. The preparation key includes the route
and selected preset as well as the physical values. Publish in revision order, discard
obsolete completions after a timeline or profile change, and report a failed preparation while the committed
field keeps running. A newer snapshot includes all accepted edits since the last publication. WATERS pairs
the map's prepared energies with the sea target by revision, keeping water-body types out of the sea crates.
The field and its map data become visible together at the start of a fixed tick, before draining body answers,
integrating floats or posting queries. The tick page identifies that publication. Tick zero seeds the route's
selected forcing. Restore selects the restored world's forcing and a replaced device reuploads that field.

For C02 replay, the example records each admitted physical publication at that boundary, starting with tick
zero. Each entry identifies the world epoch, timeline, effective tick, revision, resolved target (route,
preset and physical values under the recorded profile and seed), response time and both stages. A stage-only
entry keeps the active transition running. Replay prepares the recorded targets ahead of stepping their
ticks and applies each entry at its recorded effective tick before body answers drain. Only this record
admits physical edits during replay. The previous entries determine the powers and sheltered energies
reached at each retarget. This records causes without copying GPU fields.

Use the exponential power response of `thrum_sea_model::Transition`. Retarget from the powers actually
reached at the commit tick, including during a drag. The example declares one positive response time on both
hosts, tunable against WP10.6. Within a prepared field, wave vectors, phases, Fourier lattice and loop cycles
stay fixed even at zero power. A calm preset on a waves-capable profile therefore keeps its modes. On the
beach, reserve the trade swell's three authored sideband identities at preparation across all settings.
Keep the authored trade powers there and distribute other swell periods and directions over the compatible
long-wave basis, with each train's energy assigned once. Reuse the shore transform for that fixed basis.
On the high-lake dive with the craft, Trade and Strong both use Strong's five physical values. Trade
targets the three short-mode powers in `lake_crest_group` and gives the lake unit gain in their band.
For that target use the exposed band energy as the lake's local endpoint energy, so the gain follows the
ordinary energy blend during a change. Strong targets the unmodified Strong powers and fetch-derived gains.
Both use the route's fixed lattice and phases. The example resolves these powers and local energies together
for startup and live edits.
Use the example's existing bounded choppiness rule on the blended physical long waves, including the beach
cap. Intermediate spectra obey the sea's contraction bound. WP10 shapes the drawn wind sea after sampling it.

`thrum-sea` keeps static Fourier identities resident. Upload target powers once per accepted target and
blend start and target power in cascade evolution before the existing transforms. On retarget the GPU can
fold the previous endpoints at the effective tick into its new start powers. Between edits, only time,
blend weight and the usual bounded long-wave data change. The checkpoint's 6 MiB static bin upload and
full-spectrum CPU comparison belong outside the per-frame response. CPU readers can evaluate just the long
components and four band energies. No tick waits for a GPU result. A waves-omitted profile keeps its
[prepared capability contract](#capabilities-recipes-limits-and-knobs).

**Reading a revision.** Select the transition effective at the time being sampled. The surface, its prior
position for motion, and a capture use their own display times under C02. Body queries, including their surf
cuts, and the conformance fallback use the requested world tick. Retain the preceding revisions within the
snapshot and query windows so a frame interpolating before a change still sees the old response. Repeats,
pauses, discarded views and captures never publish forcing. An ordinary wind edit preserves wave phase,
wake, foam and temporal history. Cuts, epoch changes and profile rebuilds follow the [frame contract below](#the-surface-and-the-frame-contract).

- The map derives each sheltered gain from the square root of blended local wind energy divided by blended
  exposed energy in that band, capped at one and zero at a zero denominator. Use the sea revision's weight
  for both energies, retargeting both from their current values. Exposed sea, hollows and channel joins
  keep their existing gain rules. The surface, body samples, swash and foam births all use those gains.
  Foam transport reads the wind vector on the same response, including when a direction crosses zero degrees.
  Gather, surf reach, lens classification and the camera's medium-factor sampler follow the same forcing.
  Their culling bounds must hold throughout the blend. For a conservative
  displacement ceiling, bound each component before summing since two different trains can coexist mid-blend.
- A query stages long waves and gains for its use tick. For posted points keep the predicted forcing
  revision with the map revision. Short waves and wake keep their actual last-submitted source times,
  footprint, force-band admission and bounded carry. At drain, resolve the committed revisions for the use
  tick. If a stage or forcing edit overtook a prediction, recompose with that tick's map, long waves and
  gains and the retained ungained samples where valid. Where the edit could select a different surf fold
  or the samples cannot support the correction, take the counted CPU fallback for that body. A held answer
  follows the same validity rule. The fallback reads the current tick's map and analytic long waves directly
  from the publication, with the full field's band energies for the depth limit. Its normal omission of
  short-wave and wake displacement and the mailbox's timeline and age rules still apply.

### Wind on a lake in rain (WP56)

**What gives it away.** In the shelter walk at 24–26 s a gust carries the shower across nearly unbroken
reflections of the hills. The battery and an independent reviewer found it on Metal and hardware Chrome WebGPU
(`e6d6d2f7b`, `/Users/ryannel/Workspace/thrum/tmp/player-battery/proof17/watch.html`). That take uses the
clearing wind and the last bank patch's 2.5 m fetch for the entire walk. The hills should break into moving
streaks on open water. Their image should gather again gradually after the wind drops. Individual impacts
should still open into rings at the player's feet. A puddle under the roof should never take the lake's chop.

**One package.** Admission, the tick publication, the draw and the game query must change together. Use
[WP10's live wind](#live-wind-and-swell-wp10) and the existing [PUDDLES rulings](../ARCHITECTURE.md#seam-rulings-for-puddles)
1, 3 and 8–11. The owner's visual battery Codex session builds WP56 outside the first release. No release
place, dependency or date moves.

- `PUDDLES` WP10 finishes independently, including what its present settings can achieve. It owns the front,
  slanted shelter, wetting, drop schedule and rain rings. WP56 consumes its committed weather and finished
  `slanted-shelter` route in `examples/water`. Keep its camera, weather, rain receipts and drop timing for comparison.
- `PUDDLES` WP11 owns moving decks, the turning cabin lee and hull interception. It can use the same field on
  a lake with a queried craft. Drive the lake with world wind even when the craft runs downwind. Only the
  deck uses relative velocity. A hull shadow screens drops and leaves existing wind waves travelling through it.
  WP11 needs no new dependency. A launch with interaction waves enabled keeps its existing ambient path.

**Admission at `Water::with_live_waves`.** Preserve map-lock errors and the existing sea, basin and authored
chart cases. The following decisions apply independently, including when both newly admitted features occur.

| Input | Decision and reason |
|---|---|
| Rain bands, including spatial rain | Admit. Their own layers and clocked impacts can coexist with live wind in one wave array. Either order of the spatial rain and live wave setters works. |
| A hollows body on the map | Admit. Its levels are independent and its four wind gains stay zero. Exclude it from basin energy targets and wind roughness, including the unresolved slope tail. Keep its own rain exposure, levels and mirror bands. |
| `omit_waves` | Refuse. The profile has no ambient field to update. |
| Prepared surf | Refuse. Its shore transform and breaker depend on prepared incident modes. Retargeting those and their query cuts needs separate proof. |
| Flow bands | Refuse. They have their own evolution, carriage and current-dependent gains. The combined live field and river query are outside this lake case. |
| Interaction waves | Refuse. Retaining wake history and composing its carried heights through retargets needs a separate wake and body proof. A query alone and rain impacts require no interaction solver. |

**One wind.** At the fixed tick take the horizontal drift of the same committed weather sample that drives
the falling drops (`RainField::drift_velocity` in the recorded walk). Use it as the representative lake wind
in world metres per second. Rain rate controls impacts only. Hold rate steady and turn the wind to expose a
coupling to intensity. Changing the camera or the rain quality setting cannot steer the water. Use the existing
weather validity rule. A failed tick publishes nothing.

Seed `LiveForcing` at tick zero. Prepare a small bounded set of no-swell `wind_chop` targets for the route's
wind ranges on one phase lattice before play. Select by speed and heading with hysteresis so small changes
within a range reuse the target. Include easing and the change of direction. Use open-water fetch for the
exposed field and the upwind water reach for the basin in each wind direction. Keep the short clearing
fetch near the bank. Compute local and exposed band powers on the same basis and apply shelter once.
Commit a changed target and its basin energies together at the weather endpoint. Retarget from the power
already reached, even midway through a gust. For elapsed world time t and positive response time τ the
remaining fraction of the old power is exp(−t/τ). Tune τ against the walk. Weather acceleration never
speeds up wave phase or decay. Preserve the last chop through clearing, then return to the background field.
Record accepted revisions for replay. No separate animation, camera mask or prop in the reflection drives it.

**One sampled surface.** Prepare `thrum-sea`'s ambient field with both live powers and the reserved rain
planes. Today's rain-first choice in water preparation leaves `upload_forcing` without its buffer. Keep
the wind mip offset, periodic and near rain layers and their histories disjoint through preparation and
device rebuild. Blend in the existing evolution pass. Feed the resulting heights, gains, resolved slopes
and remaining slope variance to displacement, depth limiting and reflection filtering. Preserve the
near impacts and the handover to the periodic bands exactly once. Keep the Portable binding limits of
ruling 10 with no extra fragment binding.

Publish after applying the tick's hollow levels, exposure and rate history, before draining queries.
Keep the existing lock order (field, map, tiles when nested). Retain bounded, shared endpoint data for
the display and query windows. `LiveForcing::record_map` currently keys on spatial revision alone.
Use `Map::query_revision()` for levels as well, and select rain history and exposure by source tick and
timeline even when **neither** map revision changed. A shared pointer to the latest tiles cannot identify
a past sample. Resolve current and prior display time under C02, interpolating hollow levels once. Pausing,
repeating or discarding a view never commits a tick. Restore drops future endpoints.

At the game's use tick compose the same physical bands with that tick's levels, exposure and rain gain.
Replace the startup variances in the live rain calculation with that sample's force-band energies, including
on a held answer. Preserve WP10's footprint, age, correction and counted analytic fallback rules. Compare
at matched source times and footprints, excluding display-only detail, optical slopes and cosmetic splashes.
The near visual impact schedule adds no second physical ring to a query. Probe open water, a shallow margin
where the depth cap matters, an exposed hollow and a sheltered one. Test a hollow-level-only step and
a rain-only step between wind revisions. Use a fresh and a held query crossing a retarget.

**Cost over the existing rain walk.** Count by publication as well as by frame.

- A tick selects one target from the existing sample. On a change, the current field materialises a start
  spectrum and computes endpoint moments over the modes. Bound the retained revisions by the existing history
  window. Keep spectrum generation off the tick and frame, coalesce changes and measure the retarget spike.
  Share bed, labels and rain history. A changed level table needs 8 bytes per hollow for its CPU levels.
  A rain-only tick does no reflood, spectrum preparation or level upload.
- For three 256² cascades the existing live path keeps two f32 powers per bin, 1,572,864 bytes on the GPU
  and the same staging capacity on the CPU. Upload that pair on a newly selected publication or device restore,
  zero power bytes on ordinary frames. Reuse the phase lattice. Per active view sample the long modes and
  four energies per basin, blend the pair per evolved bin and reuse the same transforms, rain passes and
  mirror views. No extra pass, full-screen copy, GPU wait or readback. Reuse the resolved energies per query
  time with constant additional work per station.
- A fixed calm scene, a dry scene and a scene that leaves this combination out add zero work or storage
  over their respective paths. An already live dry sea keeps its ordinary costs. During a lull finish the
  response and outstanding rings. Once settled, stop issuing updates and bypass the extra blend. A prepared
  changing scene can retain its buffers for the next gust. Keep costly optical detail on the existing water
  settings. Changing detail must leave wave response, query bands and the physical rain schedule intact.
- Compare fixed and live with the same weather, camera, extent and settings, including a retarget and a
  steady interval. Record CPU tick and frame times, GPU water and frame spans where available, cadence,
  medians and tails, upload bytes and publication counts under load. Investigate hitches, unexpected scaling
  and comparable regressions around 25% under [vision decision 3](../VISION.md#decisions).

**Inspection views.** Use High and T2 `realtime` at player size on Mac Metal and hardware Chrome WebGPU.
Watch the full 32 s walk at 1× first. Also hold the bank view across the same wind sequence so the turn
away from the lake cannot hide the build and decay. Then compare T2 `fixed` views at matching ticks,
including the eave gust, rut at 22–23 s, hill reflection at 24–26 s and clearing margin at 27–32 s.
Keep the best fixed-wind control beside the result. Judge plausibility in motion under vision decision 4.
The old take locates the defect and is never an input to a check.

### Above-water inspection views (WP10)

For the 1 m views on both hosts, place the eye one vertical metre above the drawn surface at the camera's
world horizontal position and presentation time. For a fixed checkpoint intersect the local displaced
triangles, including horizontal shift, resolved bands, visual crest correction and stage. Translate the aim
point by the same amount. Record eye height, local top surface, clearance and presentation time for the
submitted frame. Use the same placement for the lake's 2 m view. The intentional lens crossing and paired
cost cameras follow their prescribed paths.

WP10.3 and the noon matrix in WP10.8 judge Calm, Breeze, Trade and Strong. The low-Sun Gale pan in
WP10.7 and WP10.8 tests temporal stability. The exposed Gale crest and foam inspection moves to WP30.
The three-look stop has been reached for the third planner round; WP10 resumes from the retained build.

<a id="gale-crests-and-whitewater-wp10"></a>

### Gale crests and whitewater (WP30)

The lead's 10 m noon view on portable Metal shows real swell with whitecaps. The nearest crowns have
flat tops like clipped mesas. A height clamp or displacement limiter is a hypothesis to test. The bright
cyan-white foam repeats in rectangular patches and looks painted onto the face. Fine normals across the
foreground make it read like crumpled foil. At 40 m the retained build separates Trade from Gale and shows
whitecaps outside the glitter. The twilight eye clears the surface, and detached spray turns with the wind;
the ageing film still spreads into patterned sheets. Use these same views and the second look's less
patterned foam as comparisons. [Lead's noon frame](../../../.orchestrate/evidence/WATERS/WP10/gale-look-3/metal/noon-10m.png) ·
[Three looks and wind turns](../../../.orchestrate/evidence/WATERS/WP10/gale-whole-look-review.md)

**Research spike.** Compare two current shipped ocean renderers using developers' talks, documentation or
released source. Identify the game and version studied. Across the comparison, trace how choppy FFT
displacement shapes the summit, how compression in its horizontal map (the Jacobian determinant) seeds
foam that accumulates and decays over time, how crest-sharpened normals are filtered by footprint, and how
foam texture adds detail within the simulated coverage. Identify what the sources establish and where
a matched experiment must decide. A short note should select the best fit for Thrum's existing cascades,
foam stocks and portable GPU budget, with a prediction for each visible defect. Useful starting points
are the shipped wave and whitecap buffers in Far Cry 6, WaveWorks in Atlas and Crest's published foam
sampling options. [Far Cry 6, ocean slides 123–132](https://media.gdcvault.com/GDC%2B2022/Speaker%2BSlides/SimulatingTropicalWeather_Weick_Colin_Zhou_Emily.pdf) ·
[WaveWorks in Atlas](https://developer.nvidia.com/blog/nvidia-waveworks-2-0-debuts-in-grapeshot-games-atlas/) ·
[Crest foam](https://docs.crest.waveharmonic.com/Manual/Appearance/Foam.html)

**Prototype before integration.** Use an isolated build or scratch scene with the retained forcing,
camera, lighting, stock warm-up and tick. At the noon 10 m crest, compare the sampled and drawn
foam-hidden sections through the summit to locate any flattening. Follow the source of a new break
through transported stock and then shaded detail to locate the rectangular patches. Compare the
resolved face normal with the final shaded normal at the same points to isolate the foil-like response.
Judge the unmarked frame and a short 1× breaking sequence first. Retain the comparison and the reason
for promoting the candidate in WP30 evidence. A prototype that still shows these defects stays off the
production path; the module's three-look stop applies within WP30.

**Build and inspect.** Integrate the demonstrated treatment into the usual water path. The drawn surface,
its normals, the breaking source and present/prior positions for motion must describe the same crest.
Include its excursion in view bounds, limit compression before the open sheet folds and filter
unresolved slopes and cover across ring joins. Foam is born on the breaking ridge and survives in the
existing transported stocks; use texture to resolve its edges and interior. Preserve swell scale, lake
fetch and the handoff to the prepared shore breaker. The authoritative field and force-band admission
still supply queries and fallback. WP30.5 compares the body mailbox on portable Metal against the
retained checkpoint `c31e686e4094`. Sample beneath a breaking crest in the integrated Gale draw.
Record the world position and use tick, then query the checkpoint with the same inputs, Gale forcing,
profile and submitted tick sequence. The complete answers at radii 0 and 0.2 m must equal their
respective checkpoint answers. Bound added samples, passes, storage and spray cover.
Whitewater opt-out omits foam and spray work. WP30.6 repeats WP10.11's capture-off 2560×1440 Gale
measurements on portable Metal. Compare full water with water absent at sea and at the lake, and each
arm with the corresponding WP10.11 measurement. Record what triggered each [cost tripwire](#cost-account)
and what the paired measurements show about it.

Use Sea of Thieves for the deck-to-masthead progression, Assassin's Creed IV: Black Flag for the tall
faces and narrow peaks, and Atlas for how the spray and foam reveal the wind. On both hosts start with
unmarked native-size noon 10 m, twilight 1 m and the noon 40 m Trade/Gale pair. Measure surface-relative
clearance as in WP10. Match and record the warm-up through successive foam steps. On each host start
in Trade, select Gale with the visitor's preset control and let the forcing settle. Compare that noon
10 m view with startup Gale at the same camera, lighting and settled forcing, allowing the same foam
warm-up. Both must show narrow breaking lips over coherent faces and irregular caps born at the lip.
From the live selection, hold camera and swell fixed for the 1× sequence. Follow a break at 0°, then
turn only the wind to 90°. Once it settles, follow new spray from a breaking lip and the thinning
streak its foam leaves downwind. On each host repeat WP10's realtime low-Sun Gale pan with the finished
treatment and portable TAAU at 2560×1440 output. Judge distant shimmer and glitter smear across
consecutive submitted frames with valid water history. A fresh reader judges the whole sea before
seeing diagnostic views. WP30.3 and WP30.4 specify the portable Metal and Chrome matrices.
When the racer needs exposed Gale, WP35 inspects the finished treatment on Apple MetalFX at noon and low
Sun, then follows the 12 m/s craft through it from the chase camera and from 40 m. Until then, WP11 uses
the existing Gale for temporal stability, capture-off cost and physical cadence.
[Rare's technical art](https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf) ·
[Black Flag ocean footage](https://www.youtube.com/watch?v=ga2ipDjr6oE) ·
[WaveWorks in Atlas](https://developer.nvidia.com/blog/nvidia-waveworks-2-0-debuts-in-grapeshot-games-atlas/)

**Candidate when the racer needs exposed Gale.** Try one render-only candidate on portable Metal, with geometry and lighting independently switchable.

- Replace offshore lift with horizontal choppiness in the existing wave sum. Seed foam where the
  proposed horizontal map's signed determinant crosses zero, before limiting the draw to prevent
  folds. Register birth and spray to the drawn lip, carry aged stock downwind, and use the limited
  map for normals, motion and bounds. Preserve body queries, wind response and mixed-map ownership.
  [Whitecap deformation](https://liris.cnrs.fr/Documents/Liris-5812.pdf)
- The direct Sun dominates the turn lane. The shader reduces filtered slope covariance to a scalar
  GGX roughness. With geometry fixed, compare covariance before and after compression. Use the
  resolved mean for the face normal and unresolved footprint covariance, including sub-cascade
  variance once, for anisotropic GGX widths and orientation. Look for tight glints on resolved near
  faces and broader, stable glitter in the distance. Retain the direct Sun and reuse the existing
  field reads and passes. [Ocean lighting across footprints](https://www-evasion.imag.fr/Publications/2010/BNH10/)

Match the retained forcing, camera, tick and warm-up. Check the foam-hidden summit and stocks.
Judge the unmarked sea at 1× around ticks 400 and 620, at another break and at startup tick 1007.
Keep middle-distance caps and low-Sun glitter legible. Park on the first failed whole look.
Only a convincing candidate earns both production matrices and the integrated cost comparison.

### Surf: the shore transform and the breaker

Surf is a capability a profile names, and it needs waves. Without it everything above stands as written: a wave
crosses a shelf unchanged and fades under the limit. With it, the long waves of a still body that has a bed,
the sea or a lake whose fetch raises long waves, are transformed as they cross the bed, and their crests take
a breaker's shape. The cascades are periodic patches that cannot turn, so the waves under 20 m are held by
the depth as before and neither turn nor shorten, a declared approximation: they are a small part of a
swell's length and die within a few metres of the waterline.

**A long wave over a bed.** A component with deep-water wave vector `k₀`, frequency `ω`, amplitude `a` and
phase `φ` becomes

`a · K(x) · cos(k₀·x + |k₀| λ(x) − ωt + φ)`,

where `λ`, the **lag** in metres, is what the bed has delayed the wave by, and `K` is the gain of its height.
It keeps its frequency. Its local wave vector is `k₀ + |k₀|∇λ`, and its horizontal displacement lies along
that.

- *The lag* solves the eikonal equation `|k₀ + |k₀|∇λ| = k(d)`, where `k tanh(k d) = |k₀|`, as the first
  arrival from the wave's **source**, where the lag is zero. Ground above the shore margin is closed to it, so
  a wave reaches the lee of an island round its sides and never through it. The depth is floored at the
  profile's lag floor, 0.5 m in the first profile, so the lag stays finite across the swash.
- *Where a wave starts.* The source depends on where the water's waves come from, and is decided for each
  connected piece of a body's water at each stage.
  - **Water that reaches the bed's edge** takes its waves across that edge: its swell and its wind sea arrive
    from outside. Its source is the bed's edge. Over a border there, an eighth of the bed's width, the depth
    the solve sees rises smoothly to deep water, so a wave meets the bed with no step in its length.
  - **Water that land encloses**, a lake in its hollow or a part of the sea cut off at that stage, has no
    path to the bed's edge, and its long waves are the ones the wind raises over its own fetch. They start
    at its own shore. A point's **sector fetch** is the longest stretch of open water upwind of it over the
    directions of the component's 45° sector. The source is the water where the sector fetch is zero: the
    waterline that faces the wave, where the wave leaves the land with the plain wave's phase. A shore the
    wave runs along has a long sector fetch and is no source, so the wave turns in toward it as it does at
    sea, and a downwind shore is never one, so nothing runs back out of a beach.
- *What is prepared.* The wave lattice has eight directions. For each, `thrum-water-model` solves the lag on
  the bed's grid at wavelengths a factor of two apart from 20 m to 640 m, and at stages a set spacing apart
  across the body's declared range, 0.5 m in the first profile. A component reads its own direction's lag,
  blended linearly in the logarithm of its wavelength and in the stage. Components longer than 640 m are not
  transformed. The lags are content, as the map is: they change only when the bed or the declared bodies do.
- *Exposure.* A component stands for a 45° sector of directions, and its energy at a point is scaled by its
  exposure there: the mean, over the sector's directions, of how much of the wave each lets arrive. For water
  that reaches the bed's edge a direction counts 1 if a straight line upwind reaches the bed's edge without
  crossing ground that stands above the body's highest stage, and 0 if not. So a windward beach takes a
  train whole and a fully sheltered lee beach laps with short waves. The sea's exposure blends back to
  ambient over the same prepared bed border, so far downwind the swell returns without a line at the edge
  of the bed. For enclosed water a direction counts the open water upwind
  along it over the body's declared fetch, and at most 1: the share of that fetch the wind has had, since a
  fetch-limited sea's energy grows in proportion to its fetch. So a lake is calm under its upwind shore,
  where the wave leaves the land with nothing in it, and carries the whole energy of its gain where the
  open water upwind is as long as the fetch the game declared.
- *Height.* `K = Ks(|k₀| d) · √exposure`, where `Ks = √(Cg₀/Cg)` is linear theory's shoaling coefficient at
  the point's depth, floored as the lag's is. The depth limit of [the last section](#waves-on-a-body-gains)
  then holds the long layer's significant height, which is now the transformed components' at the point,
  exactly as before. The swash depth is still taken from the row's gains alone, before any transform.

For an 80 m wave on a plane beach of 1 in 10, the solve on 2 m cells is within 0.34 rad of Snell's closed
form at 0°, 30° and 60° of incidence (0.69 rad on 4 m cells: the scheme is first order), and its crests in
2 m of water lie 10.9° and 19.1° off the shore's normal against Snell's 11.1° and 19.5°. Blending wavelengths
a factor of two apart misstates the local wavenumber by at most 2.0%; a factor of four would misstate it by
7.6%. Blending stages 0.5 m apart misstates it by at most 2.6% in a metre of water or more and by up to 7.9%
between the floor and a metre; a spacing of 1 m would give 11.5% and 13.8%. A component between two
wavelengths at a stage between two samples takes both blends at once, and together they misstate it by up
to 4.1% in a metre of water or more and 9.3% between the floor and a metre, at incidences from 0° to 60°. On
the grid solve's own lags at 2 m cells, against a lag solved for that wavelength and stage itself, the two
blends are 5.0% and 8.0% out, and a component given its nearest wavelength and stage with no blend is 35%
out (part W). Round an island, a wave from the
west meets the windward shore square on, the windward quarter 26° off the shore's normal, the side 45° and
the lee quarter 57°, where the untransformed wave runs 45°, 90° and 135° off and, in the lee, straight out
of the land. Its exposure at those places is 1, 1, 1, 0.47 and, in the lee, 0. Wherever the exposure is above
zero the transformed wave runs at most 60° off the shore's normal in 4 m of water, 39° in 2 m and 28° in
1 m (part N).

In a lake that land encloses, 1.4 km across and 20 m deep, no cell has a path across water to the bed's edge,
so the bed's edge alone gives it no lag at all. With its own waterline as the source every cell has one. On
the 2 m contour a 40 m wave meets the downwind shore square on, and 30°, 60° and 90° round from there it runs
11°, 20° and 33° off the shore's normal where the plain wave runs 30°, 60° and 90° off. Its exposure at
those four places is 0.95, 0.83, 0.52 and 0.19 for a declared fetch of the lake's width, and 0.03 at the
upwind shore, where the wave leaves the land. In the lake's deep water a 20 m and a 40 m wave keep the plain
wave's length within 0.9% and 1.3% and run at most 11° and 9° off its direction, bent by the shelf they left;
a run of deep water in the solve's depth at the source, four wavelengths long, brings that to 9° and 6°, and
is not taken (part U).

**A crest and its breaking index.** The transformed long waves are summed as a complex field, `Z = Σ a K e^{iθ}`, whose
real part is the plain surface. Its modulus `A` is the envelope, its argument `Θ` is the phase of the crest
that stands there, and the gradient of `Θ` gives that crest's direction of travel. All three come from sums
the evaluation already makes. The crest's **breaking index** is `b = 2A / (γ d)`, with `A` taken before the depth
limit, `d` the still depth floored as the lag's is, and `γ` the profile's breaker ratio, 0.78: the wave's
height over the height at which a single wave breaks in that depth. It is 0 in deep water, passes 1 where
that crest breaks and grows toward the waterline. The envelope rises and falls along a set, so the largest
crests pass 1 furthest out. A 1 m, 8 s wave breaks in 1.64 m of water at a height of 1.28 m, 9% under Komar
and Gaughan's 1.41 m, as linear theory is; in a 1 m sea of two trains the largest crests break in 2.3 m of
water and the smallest in 0.8 m, 46 m and 17 m off a beach of 1 in 20 (part O).

**The section.** The profile holds one **breaker section**: a table, over the phase `Θ` and the breaking index, of how
far the surface departs from the plain wave, along the crest's direction and upward, in units of the envelope
after the limit. It is the device Horizon Forbidden West bakes, driven here by the wave's own breaking index and not
by a drawn curve. The table is the profile's data, and it is held to these rules, which the model tests:

- at index 0 it adds nothing, so deep water is `SEA`'s field exactly;
- as the index rises the crest sharpens and the trough flattens, and then the front face steepens, the order
  field records give;
- near index 1 the crest is thrown forward. The throw at any index is a function of the section's height
  alone and rises with it, so the thrown curve is a shear of the unthrown one: it may overhang, and it cannot
  cross itself. A 1.4 m crest on a 25 m wave with a steepened face overhangs by 0.2 m when thrown 2.8 m and
  by 1.3 m when thrown 4.2 m (part O);
- past the profile's bore index the table has no throw and its crest and trough return to the plain heights.
  The shore profile below acts on the resulting sheet, lowering and broadening the front into the swash.

The first profile's table is made from a closed form, a phase skew for the face and a throw in proportion to
height, and is tuned against the inspected items of WP13.

**Bore decay and swash.** WP13's failed Metal view exposed a dry strip in 30 of 173 cross-shore cuts of the
f64 long-wave sheet. A representative cut had about 1 m of bared bed seaward of about 5.5 m of wet swash.
The summed trough can exceed the regular-wave limit because that limit bounds variance, while the component
amplitudes add coherently. A finer mesh or a change in opacity leaves the sheet's crossings in place. Use a
shore-local profile deformation, drawing on [Guerrilla's production breaker](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf).
[XBeach's bore and roller models](https://xbeach.readthedocs.io/en/latest/xbeach_manual.html#dissipation)
motivate letting the bore lose organized wave motion as it runs in. Thrum approximates that loss with a
bounded profile driven by the existing swell and reuses the existing foam stocks.
[WP13 handoff](../../../.orchestrate/evidence/WATERS/WP13-handoff.md)

- On a rising beach, prepare the shore-normal transects with the owning body's bed and sampled stages. Use
  each transect's still-water contour point at the current stage as the phase reference. Evaluate the same
  lagged, exposed, depth-limited long-wave sum `Zs` there for the requested time. Use this value across the
  transect, so phase varies along the shore and in time while one profile advances and retreats. Interpolate
  the reference through the tide on the same body's connected shore margin. Taper at the edge of eligible
  terrain or a body join, where the ordinary map and gains apply.
- Let `d` be signed still-water depth (positive seaward), `s` the row's swash depth and
  `c = 0.6 / (2√2)`. Set `q` to `cos(arg(Zs))` times `smoothstep(0, c·s, |Zs|)` so weak or sheltered
  arrivals drive less swash and a regular wave of the held height reaches `q = ±1`. Take `q = 0` when
  `Zs = 0` or `s = 0`. The inner profile's signed thickness is `d + c·max(d+s, 0)·q`. Evaluate it in
  world horizontal coordinates inside the existing wave support, with long-wave chop and throw faded out.
  For constant gains on a rising transect, `|q| ≤ 1` makes thickness strictly increasing with depth. At
  the two regular-wave extrema, its zero is `c·s/(1−c)` below the level and `c·s/(1+c)` above it, the
  existing draw-back and run-up (about `0.27·s` and `0.175·s`). With `s = 0` the swash stands still.
- Start blending back to the ordinary section seaward of the deepest allowed retreat, where the inner profile
  always stays wet. In the overlap, bound the negative excursion of the combined ambient geometry against
  the bed at the displaced position, with a smooth knee and positive wet thickness. Fade the floor seaward
  where the unthrown sheet's excursion bound already keeps it wet. As the bore loses throw, keep the
  cross-shore mapping ordered in the overlap so horizontal chop cannot put a second crossing inside the swash.
  Preserve the plunging shape farther out and fade any throw whose reach would intrude on the inner profile.
  Near the wet edge, taper resolved short-wave geometry so it cannot change the sign of the thickness or
  move the edge horizontally. Short-wave shading detail and the interaction waves' still-water support
  follow their existing rules.
- The section shape, bore decay and overlap width are tuned by eye for the WP13 crest, bore and swash views.
  The regular-wave extrema and the one wet edge on a rising transect are properties of the model and query.
  Use the plane-beach regular-wave case and the failed trade-wind cut to diagnose the handoff through advance
  and retreat. WP13 judges the look in submitted motion.

**Run-up after a resolved plunge.** On a surveyed beach `BreakerSection::from_beach`
continues the same incident component past impact. It replaces the regular swash above inside
a measured strip. Match the lowest bed-connected arrival in the wet overlap, removing its
cycle-mean transport by a uniform return velocity. Take the incoming characteristic there
and let the other leave from the beach. The column nearest dry land must stay dry. The two
alongshore ends are open. Blend in fixed positions and incident phase, with the original
section beyond the strip. A reef without a dry continuation keeps `from_swell`.

Advance depth, both discharges and unresolved energy with shallow-water HLL fluxes. Reconstruct
to a shared face halfway down the measured grade. A sill at the higher centre arrested thin
backwash on the coarse grid, a [known limitation](https://arxiv.org/abs/1206.4986).
Balance pressure at rest and limit each face to twice the mean depth. Use
the propagation limit in both directions. Compute both face fluxes of each
cell once. Bound the common step so the sum of outgoing transfers removes
at most 90% of the available depth. Both water and the energy it carries
then remain nonnegative without any inflow or clipped exchange. Apply quadratic bed drag. The net mechanical loss before friction feeds
unresolved motion at dissipating cells. Its decay powers agitation, bubbles and material
detail. Recover the signed centre thickness of partially flooded cells from stored volume
and local grade. The fluctuating relief consumes at most half the thickness. The query,
mesh, foam transport and short ripples share this response and the same wet boundary.

Prepare ten periods once. Use six to establish the circulation and halve
the cross-shore step for the last four. Seed the intervening centres from
the departure from still water, conserving the old knots. A partly dry
interval can lose some initial volume in this transfer. The open boundary
continues to exchange water during the four fine periods. Report the last
at 128 phases on the original centres. Split intervening energy release
equally over them with half-weight at the boundaries. The same quadrature
then gives the same total at either spacing.

A depth average alone leaves a steep jump after impact. Reconstruct the
rolling face once on publication, where a higher, faster stream catches
slower water and dissipates energy. Approximate a developed roller by
three heights, an order-of-magnitude choice from the [field comparison
with Duncan](https://purehost.bath.ac.uk/ws/portalfiles/portal/187935545/thesis_Kevin_Martins.pdf#page=160).
This horizontal support is a model assumption. [Measured roller
geometry](https://agupubs.onlinelibrary.wiley.com/doi/full/10.1029/2017JC013369)
varies. Spread each step as a falling parabola with equal area. Transfer
volume, both momenta and its share of released power only downhill
between fully flooded centres. Stop at equal levels, preserve the
terminal film and leave the open ends fixed. This reconstruction can
lose mechanical energy and cannot add it. It never feeds back into the
next step.

On each dissipating face let the top advance relative to the foot for
one gravity fall through the drop. Scale spreading and travel by the
ratio of squared closing speed to gravity times drop, up to unity. Fade
at the shoulders and over shallow cover. Subtract the speed weighted by
the local drop and that fade. The centred offsets then contribute zero
signed area to the sampled surface at a phase knot. Bound travel by the
drop, two intervals and the breaker reach. This allows an overhang.
The projected cut and the full surface read the same offsets. Limit the
sum of absolute pressure mode slopes to one so their alignment cannot
substitute for a steepening crest. The [breaking wave
comparison](../../../.orchestrate/evidence/CLOUDS/crossing-light/roll/README.md)
checks the published samples separately from the rendered sheet.

Bound the published table at 16,384 cells per phase. The sea walk uses
71 by 169 centres and drag 0.005. Its four f32 channels take 23.4 MiB.
The surface offset adds 5.9 MiB on the host and 5.9 MiB on the device.
Pair it with the existing 5.9 MiB material offset on the device in the
same texture loads. The temporary preparation mesh grows to 141 by 169
centres here. Other waters omit the strip.
The [resolution study](../../../.orchestrate/evidence/CLOUDS/crossing-light/spacing/README.md)
compares both directions of travel against a finer solve. This remains
one-way coupling for a steady periodic swell and a fixed bed. Outgoing
water cannot change the offshore train. No infiltration, sediment
transport or evolving sand wetness is implied.

**Readers.** The transform, section and swash are one function, in `thrum-water-model` in f64 and in WGSL,
read by the field cache, the query and the foam's births and carriage. Use the final sheet for wet/dry,
depth, normals and motion, including in the overlap. On the GPU the lags are one array
texture and the exposures another. Where a crest overhangs, a column holds more than one surface: the query
answers the highest, by [a cut of the sheet](#bodies-and-the-query), and the surface is drawn as the
displaced sheet it is. Inside a chart's join the
transform is the joined body's, taken at the join's weight, so it follows from the row as the swash depth
does and the surface still meets across an end.

**Declared approximations of the regular swash.** Linear ray theory up to the break: no set-up of the mean level, no longshore or
rip current, no reflection from a steep shore and no diffraction, so energy neither gathers on a headland nor
leaks into a lee. The first arrival leaves a crease where two fronts meet behind an island, in water the
exposure has already calmed. The outer bore follows the incoming phase at the floored depth, then gives way
to the bounded swash profile. This profile is a shoreline displacement approximation. The blends misstate the
wavenumber by up to 4% in a metre of water or more and 9% between the floor and a metre, and the first-order
solve adds its own: 6% in a metre of water and 3% in two on a beach of 1 in 10 at 2 m cells, a third of that
on 1 in 30 (part W). An enclosed lake's waves start at its upwind shore with the plain wave's phase, so the
shelf they cross first bends them by up to about 11° in its deep water; their energy grows in proportion to
the open water upwind and not by a growth law of their own; and an island in a lake starts them again in
its lee. Nothing leaves the sheet as spray.

### Carriage by the current

Where the map has a current, everything on the surface travels with it.

- **State** is moved exactly: foam drifts with the current, and interaction waves are carried by their window's
  mean current as a phase shift for each wave vector inside the same step. On a beach foam is also carried by
  the sheet of [the swash](#whitewater).
- **The foam pattern**, which is a function and has no state to move, is read at a place carried back along the
  current, by two samples half a period apart that cross-fade, so the pattern moves downstream at the current's
  speed and its distortion is renewed before it shows. The period is a profile value.
- **The cascades** are functions too, but they are waves: two displaced samples of one wave cancel and turn its
  phase back during the fade (WP9's first review). So a cascade is read at one place carried back along the
  current, and preparation chooses how from the chart's own currents, in three ways.
  - **One current over the whole chart.** The place moves back at that current. Exact.
  - **A channel's flow**: one direction along a map axis, one speed across each section, and a speed free to
    change from section to section, as where a channel narrows. Preparation stores a coordinate along the
    channel that advances by the mean speed over the local speed, and the cascade is read at that coordinate
    moved back at the mean speed. A ripple passes each section at that section's speed, closing up where the
    water slows and drawing out where it quickens, and nothing builds up as the clock runs. Where the channel
    joins a lake or the sea the carried cascade gives way to the receiving water's by the joined current. The
    example's channel is carried this way.
  - **Any other chart**, one sheared across its width, turning, or joined to another chart. A reference current
    moves the place back continuously, and the rest of the local current is an offset that two cross-faded
    samples renew, within a period short enough that the offset never folds. The reference is the mean current
    along each unbroken run of cells flowing one way, so still water has none and stays still.
- **Bodies** feel the current through the query, and the game's own drag carries them. The query reads a cascade
  at the same carried place as the draw, and the slope and horizontal displacement it answers are the
  surface's in world metres: the cascade's own, taken through how the carried place changes from point to
  point, in all three ways.

**Any other chart is a declared approximation.** A function with no state cannot follow a general flow exactly,
and the third way is proved only on the charts WP9.2 names. It leaves two things undone. Where the current
changes along a run, ripples longer than the renewed offset travel at the run's mean speed and not the local
one, while shorter detail and the foam travel at the local one. And where two runs side by side differ in
their mean, the pattern between them is sheared further each second. Neither happens in a channel's flow, so
neither shows in the example. Whether they show on a solved river is [for `RIVERS` to find](#open-questions)
on its first solved reach; the remedy would be carried state, or a renewal that suits a wave, as a work
package here. No builder of WP9 chases either.

The long waves are not carried: a body with a current is a chart, and its long-wave gain is zero outside its
mouth's join. The swell a join lets in is not shifted by the outflow, a declared approximation.

### Time: content, functions and state

Water holds three kinds of thing, and time reaches them differently. **The map is content**: it changes only by
a body's stage, which is set with the tick and interpolated to the display's time as any game value is.
From WP46 the level is interpolated and the wet support under it is a tick's
([one sample of the map](#one-sample-of-the-map-shared-and-built-once-a-tick-wp45-wp46)).
The shore transform's lags and exposures are content too, and its breaker section is a function of the wave
field that holds no state.
**The wave field is a function of time.** At full cadence it is evaluated every presented frame at the
display's time `t = C − 1 + α` in ticks, where `C` is the frame's committed tick and `α` its interpolation alpha (C02); that is
[`SEA`'s](../SEA/DESIGN.md#time-the-field-is-evaluated-at-the-displays-time). Gains and carriage are applied as
the field is read, so they add no state. The [cadence knobs](#capabilities-recipes-limits-and-knobs) let
the display carry a field-cache sample or a visual-only wind cascade between evaluations.

**Interaction waves and foam are state.** The text below calls the interaction waves the wake, after their first source. Each is the integral of what bodies and breaking waves did, and advances on the
committed tick through `EFFECT-GRAPH`'s
[state table](../EFFECT-GRAPH/DESIGN.md#state-time-and-the-tentative-frame-wp2). The seam runs a producer once in
a frame, so each operator takes the number of ticks to advance as a parameter:

| Layer | A frame *n* ticks ahead | A full frame: the first of an epoch, a backward tick, a new timeline, a replaced device |
|---|---|---|
| Wake | One step of `min(n, 8)` ticks ([interaction waves](#interaction-waves)) | Reset to calm, and the scene's status says so |
| Foam | One step of `min(n, 8)` ticks, each operator written for a step of any length ([whitewater](#whitewater)) | Reset to none |

**The catch-up bound is 8 ticks**, 133 ms at a 60 Hz tick. Ticks beyond it are counted as dropped and reported:
the wake's waves and the foam's ageing are then that many ticks late, and nothing else changes. The bound is
where the wake's one-step error is still small (part A: 0.16% of the field's RMS height after one 8-tick step,
1.4% after one of 16).

**Two endpoints, for state only.** State cannot be evaluated between ticks, and a wake that stepped at 60 Hz
under a hull drawn at 120 Hz would judder against it. So the wake and the foam are each kept in two banks, the
endpoints: the state at the committed tick `C`, and the state at the tick committed before it, `P`. Each bank
carries the tick it holds, and the ticks commit with the frame. The surface draws the blend of the two at weight
`w = clamp((t − P) / (C − P), 0, 1)`.

| Frame | The banks once it is submitted | What the surface draws of the wake and foam |
|---|---|---|
| The same tick: a repeat frame, a pause | Unchanged | The blend at `w` |
| *n* ticks ahead, *n* ≥ 1 | The bank that held `P` now holds the new tick: `(C, C + n)` | The blend at `w`. For *n* = 1 the endpoints are one tick apart and `w = α`. For *n* > 1 the older endpoint is *n* ticks old and `w` runs from `(n − 1)/n` to 1 |
| A full frame | Both hold the frame's tick: the wake calm, no foam | That state, unblended, until the next tick. History is marked invalid |
| Discarded | Unchanged: nothing commits, under the seam's tentative rule | Nothing |
| Capture | Unchanged: the seam runs no producer and keeps the state, whatever the capture's tick | The committed endpoints at the capture's own `w`, under the wave field at the capture's `t`. A capture at another tick shows the committed wake and foam, not that tick's |

A blend is right for these two. Under a moving hull the wake is forced, and a blend of two dents a few
centimetres apart is the dent at the hull's interpolated place to second order; the free waves it misstates are
small. For a wave of amplitude `A` and frequency `ω`, endpoints one tick apart misstate it by at most
`A(ωΔt)²/8`: 0.5% for a 0.4 m wave at a 60 Hz tick (part G). Endpoints `s` ticks apart, in the one tick that
follows a hitch, misstate it by at most `A(ωΔt)²(s − 1)/2`, and never by more than `A(ωΔt + 2/s)`: at `s = 8`,
0.3% for a 20 m wave, 3% for a 2 m wave and 15% for a 0.4 m ripple (part B). Both are declared approximations of
the wake alone. Motion uses the wake that was actually drawn at each endpoint of the presentation interval.

A history pair's bindings do not offer the older side on a frame whose producer was skipped, so the endpoints are
two persistent banks, each written by its own skippable producer. On a frame that advances, the producer of the
bank that holds `P` runs; on a full frame both run. `EFFECT-GRAPH` needs no change for this.

### The surface and the frame contract

**Drawn body by body, shaded as one.** The sea is drawn by a camera-centred mesh whose spacing doubles outward,
snapped to the world so vertices do not swim, closed to the horizon by a far skirt. Every other body is drawn by
tiles over its own bounds and shore margin, with spacing that follows distance. A vertex takes its body's row,
continued a little past its shore and past a chart's end at weight 1, so no triangle ever joins two levels. A
pixel is shaded only by the body the map names at its **rest place**, the place its surface point had before
the waves displaced it, which the vertices carry. Two bodies' meshes are therefore complementary parts of one
displaced sheet: where their tiles overlap there is neither a gap nor a doubled surface, and at a join, where
the map's rows agree, the two parts meet in height and slope. The ground's own depth cuts each shoreline.
Earth's curvature is not modelled; the sea covers everything below the level horizon that the ground does not.

**The sheet and the film.** Inside a body's wave support the surface is drawn over the shore margin as it is
over still water. Where it stands above the ground it is the swash, a sheet that runs up the sand and thins to
nothing at its edge, cut by the scene's depth as every waterline is. Where it stands below the ground, on sand
the waves wash, draw a **film** on the ground. It has no thickness. The ground shows through the
reflection and the foam the sheet left. Outside solved swash use a reflection weight of 1 at the
still waterline, falling to 0 at the regular wave's reach. For a surveyed beach use the local
time since the sheet last covered that part of the bed to one capillary length (2.724 mm).
For the draining film, interpolate the centred bed slope between survey samples. This
keeps the reflection continuous where the drawn sand changes triangles. Opaque depth
still determines where the film can show.

Take one bit per published phase and cell of the signed run-up solution. These 128-bit masks and
the local excursion lengths occupy about 190 KiB on the sea walk. Keep them immutable after the
moving part of the surf cache, before the cavity. Find the last wet phase across wrap with four
word scans. Read the incident phase at the inlet centre because the strips already carry the lateral
delay. Between fronts use laminar film discharge per metre `g sin(β) h³ / (3ν)` over one excursion
length L. The relative thickness `1 / sqrt(1 + 2 g sin(β) h₀² t / (3ν L))` estimates the remaining
smooth fraction. Interpolate through recharge and between neighbouring cells. Stranded bubbles
retain at least their own support. Blend out at the surveyed boundary. Keep the regular weight
without a matching driver, solved beach or room in the storage binding. No extra stepping,
render target or dispatch is needed. This models gravity drainage on an impermeable slope.
Infiltration and longer lived sediment moisture remain open.

The
film is drawn with a depth bias so that it neither fights the ground nor floats over it, and it writes no scene
depth: under it the depth stays the ground's, so a reader of depth finds water only where the sheet stands. It
is a declared residual and not water: the query answers dry under it, nothing is born on it, and it has no
optical depth (C07, C09). How dark
wet sand is belongs to the ground's material, and so to `PUDDLES`.

A vertex is displaced from its level by the long waves (the field cache) and the cascades its spacing resolves,
at its body's gains, and by the interaction waves. A pixel takes its normal from the same layers down to its
footprint and its roughness from the slope covariance of everything smaller (Bruneton's geometry-to-BRDF
transition, through the LEAN moments).

**How the surface reads the wave field.** Every layer is kept at the rest place and drawn forward, as the seas
that ship are: Tessendorf's choppy FFT in Sea of Thieves, HDRP and Crest, whose camera-centred levels move each
vertex by the displacement found where it rests. Five rules settle it:

- *Forward, never inverted, for drawing.* Each level of the field cache holds the long waves' displacement in all
  three axes, its derivatives with respect to the rest place and its rate of change, evaluated at rest places
  snapped to that level's texels, as the cascades are. A vertex resting at `r` stands at its level plus the summed
  displacement at `r`, horizontal part included, so the rest grid crowds into each crest and spreads over each
  trough. A pixel reads every layer at its interpolated rest place and carries the summed slope and covariance
  through the inverse of the summed horizontal Jacobian. Finding which rest place lies under a world point is the
  query's work and the highest-surface cut's, and never the drawn surface's. On a fixed world grid a compressed
  crest turns over about a texel. At the 4 to 8 m spacings seen from 40 m up, a 53 m wind sea's crests are then
  drawn 8 to 28 times rounder than they are. The forward form draws them within 1.3 to 2.3 times their true width
  (part Z). The forward cache also costs one evaluation a texel, where the inversion iterated. The inverted
  cache took 3.6 ms a frame in WP2's captures, against the sea design's estimate of 0.2–0.3 ms.
- *Filtered over the pixel's footprint, not its longest side.* Each layer a pixel reads, the cascades and every
  cache level, is a filterable texture with a full mip chain. Its texels hold the LEAN moments: the mean slope,
  the slopes' second moments and the Jacobian's mean and square. The pixel reads it with trilinear anisotropic
  filtering, at the highest anisotropy the capability record admits, which is 16 on both first targets. The
  moments are linear, so the hardware's average over the footprint's ellipse gives the right mean and covariance
  at any anisotropy (Olano and Baker's LEAN mapping). Under a grazing view the footprint's long side is the
  distance over the height times its short side. Choosing detail by the long side turns every wave under 20 m
  into one mean slope and one variance about 600 m out from 40 m up, 60 pixels under the horizon, and every wave
  under 160 m by 2.4 km. That is the smooth belt of WP2's first build. Read over the ellipse, waves under 20 m stay resolved to about 1.7 km, and the
  wind sea to the rows where it is under a pixel tall (part Y).
- *Nothing is dropped.* Whatever a layer stops resolving joins the covariance, whether by its level, its mip or a
  fade with distance. A fade that removes resolved slope and adds no variance leaves the far sea smoother than
  the sea.
- *The far sea is its statistics, lit as such.* Where no texel resolves a wave, the pixel's light is the BRDF of
  the slope distribution (Bruneton, Neyret and Holzschuch 2010). That is the mean Fresnel over the visible slopes,
  the Sun's lobe, and the sky round the reflected direction at the covariance's roughness. A visible facet that
  reflects below the horizon sees another wave, not the ground the sky model holds there. So the environment's
  lobe is taken from the sky at and above the horizon. The far sea's tone then meets the resolved water below it
  and the sky above it with no step. The [directional sky
  lookup](../ATMOSPHERE/DESIGN.md#reflected-sky-at-the-horizon) keeps
  both filtering stages on the upper side for these facet directions.
  Open sea uses the atmosphere's finite air operation for a ground
  hit, including the planar horizon skirt. Other water slots keep the
  general air operation. No change to depth or reflected direction.
- *Crests read by their light as well as their shape.* The [optics](#optics)' thin-crest term is part of the
  surface from its first frame. In-scatter grows where the surface stands high and is compressed, lit only by
  the lent Sun and sky, as Sea of Thieves' wave-peak mask does from the same displacement. WP8 judges its glow
  against a low Sun.

The horizon these rules give is physical. From 40 m up, a wave is under a pixel tall within a few pixels of the
horizon, so the last rows are statistics and carry no resolved texture. WP2.2's "band" is something else: a strip
whose texture stops at an edge, or whose tone steps from the water below it or the sky above.

The water draws in `EFFECT-GRAPH`'s `after-opaque` stage, once for all its bodies, and writes the frame contract for its pixels:

- **Depth.** The water writes scene depth wherever its surface stands above the ground; the film writes none. Reconstruction's depth test and any later medium, such as a cloud march
  that must stop at the water, then see the water as the nearest surface. This needs
  [a ruling](#what-waters-asks-of-other-modules).
- **Motion.** Apply C07 to the same material point in the current image and the image accepted as history for
  this view. Project its two positions with their unjittered transforms. Write previous minus current in
  render pixels, positive down. Use the actual interval between interpolated sample times, including repeats
  and forward skips. Commit the previous sample only on accepted history-advancing submission. A discarded
  attempt or a fixed capture leaves that sample available to the next submission.
- **Water deformation.** Retain one bounded previous drawn displacement field with its world origin, coverage
  and revision, or reevaluate the prior displacement from its time and retained parameters. Include the
  displayed wave phase and forcing, body stage, surf and crest deformation and interpolated wake where present.
  A held cascade has the age it had when drawn. Current wave velocity times a long interval can miss even the
  direction of travel across a crest. Resolve the two endpoints wherever that approximation loses correspondence.
  Where coverage was lost on a moving mesh or a prior deformation cannot be recovered, mark those pixels invalid.
  Wake and foam still advance by their own bounded tick rule.
- **Rejection and reset.** Submit depth and motion for disocclusions, reactive coverage for foam, glitter,
  changing reflections and the meniscus, and invalid motion for missing correspondence. The existing
  reconstructor owns depth rejection and colour clamping. Ordinary forward tick gaps preserve water history.
  First use, a cut, a full frame (including backwards time or epoch loss), a water rebuild, incompatible
  profile/body replacement and the existing foam-pattern and quality invalidations still reject the affected
  history on the first submitted image. The next compatible submission can reuse that image even across a gap.
  At either lens crossing reject the old optical path for pixels that change medium. Pixels with continuing
  correspondence and the view's reconstruction history stay continuous.

**Why WP10 changes WP2.4's multi-tick rule.** In the checkpoint's reserved-GPU lake take, 90 of 91 adjacent
submission pairs span multiple ticks, with a median advance of three. The submitted seabed and shaft takes
also have a median advance of three. The renderer discarded ordinary motion whenever the simulation got that
far ahead of the previous image. AMD's FSR2 integration supplies frame-time delta separately from camera-cut
reset and rectifies reprojected colour where depth or shading disagrees. Epic's TSR guidance traces animated
geometry through the previous frame's deformation parameters. Both support retaining usable correspondence
at variable frame intervals. WATERS supplies those inputs through the existing C07 interface.
[Submitted lake samples](../../../.orchestrate/evidence/WATERS/WP10/resume-next/exclusive-lens.json) ·
[AMD FSR2 integration and colour rectification](https://gpuopen.com/manuals/fidelityfx_sdk/techniques/super-resolution-temporal/) ·
[Epic TSR motion and shading rejection](https://dev.epicgames.com/documentation/en-us/unreal-engine/temporal-super-resolution-in-unreal-engine)

Where surf is in view the mesh is refined along the band where a crest's breaking index passes 1, because the section
stretches the sheet there. The section's throw is scaled down as the mesh's spacing grows against the wave's
length, so a breaker too far to resolve is a steep white wave and never a torn one.

The camera may stand on either side of the surface. [Under water](#under-water) says what it sees from below.

### Bodies and the query

**The query.** Once per tick the game posts sample points for every body: position, a footprint radius, the tick
the answer will be used at, and the body's ID and generation. One batch a tick answers them all from the water's own state, never from the field cache or the camera, and never one batch for each body or point. It is one compute dispatch, and the passes of [a cut](#bodies-and-the-query) where points lie in surf:

- the map: the body of water at the point, its level, bed, depth and current;
- long waves, evaluated analytically at each point for the tick it will be used at, at the body's gain, through
  the shore transform and the breaker section where the profile has surf;
- the wind cascades admitted by the [physical profile](#capabilities-recipes-limits-and-knobs), read at the
  body's gains from the last submitted view's full-cadence evaluation. Radius zero reads the base mip of every
  admitted band. A positive radius selects the footprint mip in each of those same bands;
- the wake, read from its windows, with **the body's own static dent added back** (below).

The same admission applies to the GPU sample and to a pending answer recomposed after a stage change.
A visual-only band contributes zero height, slope, velocity and height rate and reports no source time or
support, at every display cadence. Admitted bands keep their source times and the carry bound below.
This reuses the submitted cascade textures and skips the visual-only reads at every query point. Evaluating
a second short-wave field for the tick would pay for transforms and mip storage for waves this profile
omits from body forces.

The wake's share of an answer is the height the wake's own state holds at that place and tick, which is the
height the surface draws there, with no gain between them. A float lifted by half a crest would still rise when
the crest came and lie still after it, so WP6 compares the two directly: a query's height against the wake's
endpoints read back, at points clear of every footprint, where no dent is added. No second wake solver is needed.

Crests sharpen because displacement is horizontal as well as vertical, so the surface above a world point is
found by inverting that displacement. Where no crest can be thrown onto the point, a fixed-point iteration on
the horizontal displacement does it, a contraction, and the oracle iterates to convergence.

**The highest surface.** Under a thrown crest the map from rest place to world place is many to one. It is
`F(u) = u + P(u) + T(u)·n(u)`: the plain displacement `P`, and the throw `T`, the section's departure along the
crest's direction `n`, both taken at the rest place `u`. The plain iteration then settles on one of the
surfaces in the column and not on the highest: on part O's section it stops in the trough under the lip at 52
of 501 points across a wave, up to 0.92 m low, with no residual to show for it (part V). Nor does a search
along the crest's direction at the point find it. In a sea of more than one train the envelope and the
direction change from place to place, so a surface arrives from beside that line, thrown further than the
envelope at the point allows: on two crossing trains such a search is wrong at 33 of 676 points, by up to
0.62 m (part X). So the surface over a point is found the way it is drawn, forward, by a **cut of the sheet**
within the point's **throw reach**.

- **The throw reach** is how far away a rest place can be and still stand over the point. It is a ceiling
  that needs no wave evaluated. The **amplitude ceiling** at a depth is the sum of the tick's long-wave
  components, each at the body's gain and at its shoaling gain in that depth, with every exposure taken as 1;
  no envelope in that depth exceeds it. The **throw ceiling** at a depth is the table's largest throw over
  every envelope up to the amplitude ceiling, each at the breaking index it has in that depth. It is zero in
  water too deep for any crest of the tick to be thrown. The **displacement ceiling** is the largest plain
  horizontal displacement those amplitudes give. A point's throw reach is the largest throw ceiling and the
  largest displacement ceiling, added, over the depths the bed has within the reach itself, at the body's
  stage and floored as the lag's is. It is found from coarse to fine: the body's whole range of depths gives
  a first reach, and the bed's lowest and highest height within that
  reach, read from a min-max pyramid of the bed that is prepared with the lags, give the next, twice in the
  first profile. Every round's reach holds every rest place that can stand over the point, because such a
  place lies inside the round before and so in a depth that round took its ceilings over. On part X's sheets
  no thrown rest place is further from its own world place than 0.92 of the reach there.
- **The cut.** The sheet is evaluated forward at the nodes of a square lattice of rest places, fixed in the
  world, of the profile's **cut cell**, 0.25 m in the first profile. Every cell within the point's throw reach
  is two triangles of the displaced sheet, and a triangle whose plan holds the point is a surface in the
  column, at the height interpolated across it. The answer is the highest. Nothing in it follows a direction
  or inverts a map: however far and whichever way a rest place was thrown, its triangle lies where the
  surface is drawn.
- **Coarse to fine.** The reach is a ceiling over every sea the tick's components could make, and in a gale
  it is many times further than any crest is thrown. On the island's gale the reach is 87.5 m; the highest
  surface's rest place is 0.6 m from its column at the median and 16.6 m at the furthest
  ([part AA](../../../.orchestrate/evidence/WATERS/WP19/query-reach-study.md)). So the cut is made in two
  passes, and only the first covers the reach. The first evaluates the sheet at the nodes of the **coarse
  lattice**, fixed in the world as the cut's is, whose **coarse cell** is a whole number of cut cells, 2 m in
  the first profile. A coarse cell is kept for the point when the box round its four displaced corners, grown
  by the cell's **landing margin**, holds the point. The margin is the cell's own. It is the profile's
  **margin floor**, 0.5 m in the first profile, added to the profile's **bend factor**, 1 in the first
  profile, times the cell's **corner spread**: the largest difference in displacement between two of its four
  corners. Where a crest is thrown, the corners of a cell are displaced by different amounts and the sheet
  between them bows out of their box, so the margin grows where the bow does; in open water the spread is
  centimetres and the margin is the floor. The second pass makes the cut above, at the cut cell, inside the
  kept cells alone, and the answer is the highest triangle it finds. The points of one body share one coarse
  pass over the union of their reaches, and a node that two of them need is evaluated once.
- **Refinement.** The highest triangle gives a rest place by the same interpolation. Newton's method on the
  assembled map moves it until it maps to the point within the profile's column tolerance, 1 mm in the first
  profile, and the answer's height, slope and velocity are the surface's there. So a point that passes into
  a throw reach sees no step beyond that tolerance, and a float does not feel the lattice. A hit that does not converge inside its
  cell, as the map's Jacobian allows at the very edge of a fold, keeps its interpolated height. In part X an
  interpolated place maps up to 0.14 m from its column, and all 16,526 refined answers land within 1 mm.

Where no depth within the reach has a throw ceiling above zero, which is everywhere but near water shallow
enough for a crest of the tick to be thrown, there is no cut and the answer is the plain iteration. The model
in f64 and the dispatch on the GPU make the same two passes on the same lattices, with the same margin rule.

What a cut can miss is a fold thinner than a cell: the edge of a lip. Its answer is then the highest surface
at a point no more than one cell away, and never the water under a lip longer than that. Part X holds it to a
cut of a lattice eight times finer, made with no reach in it, on three sheets: part V's straight section; the
design review's two trains crossing at a right angle, 0.47 m and 0.23 m; and a beach of 1 in 20 where three
trains of a 3.2 m sea shoal and turn and the section follows the breaking index. At every one of 82,619
columns, 1,062 of which hold three surfaces or more, and at cells of 0.5, 0.25 and 0.125 m, the answer lies
between the least and the greatest height the fine cut gives within one cell of the point. Of 1,200 rest
places of known height over their own world place, the 0.25 m cut answers below 28, and each of those stands
within 46 mm of a lip's edge. The review's own witness is found, to the micrometre. WP12.12 holds the model to
such a cut on such sheets, written in the test, so the GPU is compared with a model whose branch is
established.

**Layer by layer, and not the lens's cut.** A query's answer is summed layer by layer at the world point: the
long waves' surface there, found by the iteration or the cut above, then the cascades and the wake read at
that point. The drawn sheet sums every layer at the rest place before it is displaced, so the two differ by
the short waves' horizontal displacement and by where under a long wave's shift they are read: about 33 mm
in a trade wind at sea, with the same statistics, and less over a footprint's mip. That is a declared
approximation of the query and it stays. A float 33 mm off the sheet shows nothing. The summed sheet would
put a cascade read in every node of a cut and bring horizontal displacement under the carry bound, and it
would change every answer that WP5, WP6, WP13, WP19, WP21 and WP25 proved. So these keep the query as it
is: the example's floats and craft, the wake's static dent and the lift WP6 compares, the surf query's
age and its Metal check, `RIVERS`' carried floats, a float on `PUDDLES`' water, the conformance fallback in
`thrum-water-model`, and [the interface](../ARCHITECTURE.md#interfaces). Only
[the lens](#under-water) reads the summed sheet, through its own cut, because its line must meet the drawn
surface to a pixel where a float need not. The lens takes nothing from a query's answer, and a game takes
no height from the lens.

What the coarse pass can miss is a part of the sheet inside one coarse cell that lands further outside the
box of that cell's corners than the cell's margin: a bend its four corners do not show. The answer is then
the highest of the surfaces the kept cells hold. A margin of one size does not hold the sheet. The design
review's column in the island's gale, at 2.0 s and world (−142.177, 8.880) m, holds three surfaces with the
highest at +1.103 m, and 2 m cells with a fixed margin of 0.5 m answer −0.806 m, the water under the lip.
[Part AB](../../../.orchestrate/evidence/WATERS/WP19/coarse-rule-study.md) measured the whole sheet: in
294,400 coarse cells over that gale's breakers, at 40 times, the sheet lies up to 1.03 m outside a 2 m cell's
corner box and further than 0.5 m in 110 cells, and it does so where the corners are spread. With the bend
factor at 1 no cell needs a floor above 0.08 m, so a cell's margin is at least 1.7 times what it needed. At
51,658 columns of ten of those times, 47,657 of them under a fold, where the throw has turned a triangle of
the cut over, the rule lost no surface and answers the
review's column at +1.103 m, where the fixed 0.5 m lost the highest surface in 91 columns, by up to 4.1 m.
At the same factor a 4 m cell needs a floor of 0.31 m and a 1 m cell none. The rule is measured on one bed
and one sea and is not a bound, so WP19.1 holds the two passes to the whole cut, the cut-cell lattice over
the whole reach, on the three production sheets, on a sheet of many trains, and on the island's gale at the
review's column and under its folds. The coarse pass is tested against the cut it replaces.

**What the cut costs.** A node is one evaluation of the long waves and the section, where a plain point costs
a few. The whole cut, the cut-cell lattice over the whole reach, is about 1,200 nodes for a 1.4 m wave thrown
4.2 m and 3,500 to 5,500 under the 3.2 m sea of part X. In the island's gale it is 495,000 to 990,000 nodes a
point. WP13's record measured 47 million nodes and 18.9 s of GPU time for one tick of eight floats in the
breakers, against 0.2 ms with surf off
([the paired record](../../../.orchestrate/evidence/WATERS/WP13/surf-cost.json)), and no game can wait for
that. So the two passes are the mechanism and not an option. On the same gale the coarse pass is about 7,800
nodes over the reach for a body. The fine pass is about 480 nodes for a point in the breakers at large, about
2,300 for a point under a fold and 5,508 at most: about 86,000 nodes a tick for the eight floats, and about
174,000 with every station under a lip (part AB). What the query must meet is its age contract, below, with
the floats in the breakers and the game running, and WP19 shows it.

The rest is the builder's, held to the model by WP13.1 and WP19.2. The nodes are independent, so the dispatch
may spread them over the GPU as the field cache does for the same sheet. A coarse cell may be skipped when
the ceilings at its own depth, taken after the depth limit, cannot carry it to the point, since those are
still ceilings. No long wave is shorter than 7.7 m, a 20 m wave over the lag's floor, so the component sums
may be taken on a coarser lattice and interpolated. The cut cell, the coarse cell, the margin floor and the
bend factor are the profile's knobs: a larger cell of either kind, or a smaller floor or factor, widens what
a cut can miss. WP12 records
what the model's cut costs, WP13 a tick with every float in the breakers, and WP19 the same tick again.

Each answer is the body of water at the point with its depth and current, the height, the slope, the surface's
velocity (the current and the waves' together) and the time derivative of height, with one support flag per
layer, and it is **valid at the use tick** its point asked for. A point that is not wet now says it is dry: ground beyond the water, and the swash between waves, where the depth it reports is negative. The dispatch brings every layer to that tick
before it sums them: the long waves are evaluated there, the height of the cascades is carried there by its
rate of change from the display time `t` of the last submitted view, and the wake's from its state tick. The
answer carries the use tick and the times it was made from. A game that uses an answer at another tick moves
the whole answer once, by its time derivative from the use tick, so no layer is extrapolated twice. For a
wave of frequency `ω` carried `Δt` the remaining error is at most `½(ωΔt)²` of its amplitude, reported per
profile.

**The carry bound** is how far a layer read from frame state may be carried, and it is the profile's: **five
ticks** in the first profile. An ordinary post needs four of them. A float at tick `C` asks for tick `C + 2`,
and its batch goes ahead of tick `C`'s view (below), so the newest cascades are the view before's. That view
committed tick `C − 1`, and its display time is `t = C − 2 + α`: a carry of `4 − α` ticks, more than three
and at most four, on every tick of a world that draws each tick. The wake's state is at tick `C − 1`, a
carry of three. The fifth tick is for an advance that completes two ticks, or one that follows a single view
the host did not submit, so that neither costs a float its short waves. At five ticks the error above is
1.1% for a 20 m wave and 11% for a 2 m wave, whose height is centimetres (part G's formula; three ticks,
the bound while the batch rode the frame, gave 0.4% and 3.8%).

**Admitted by the tick.** The batch is a [tick pass](../EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6) and not a
pass of the frame. The frame host asks for it in every advance that reaches the device, records it and submits
it by itself, ahead of that advance's view and whether or not a view is drawn, and the readback's map starts
when that submission is made. So a batch posted in a tick whose view is skipped, for want of a frame slot or
a drawable, is on the device in that tick. The one exception is the stage's own: at the host's bound on
outstanding tick submissions the host records no batch, counts the refusal and asks again at its next
advance ([rule 5](../EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6)), and the posts wait in the mailbox as they
do for any batch not yet made. As a `simulate` pass it waited for the next view the host
admitted: WP19's first running record delivered 69% of open-water answers within two ticks and none within
one ([record](../../../.orchestrate/evidence/WATERS/WP19/surf-running.json)). The water still submits
nothing itself (C06).

What the batch reads is the same in kind and may be older. The long waves, the shore transform and the cut
are evaluated at the use tick from inputs the batch stages itself, so they do not age. The cascades, the
wake's windows and the map's products on the GPU are as the last submitted frame left them, and the water
knows the time and tick each holds, because it committed them. Each is brought to the use tick from there by
the rule above, and the answer carries those times as before. Skipped views lengthen the carry. A layer
whose carry would pass the carry bound is carried to the bound and no further, and its support flag is
cleared, so a game can tell: in the first profile that is a source more than five ticks behind the use
tick, two views or more gone unsubmitted at a 60 Hz draw. Inside the bound the flag stays set, so an
ordinary answer has supported cascades at its use tick. An answer is never made from what a frame recorded and did not
submit: the batch stages its own inputs and takes the frame's state only from what the frame's passes wrote.
Where the host may not touch the device, after a loss or in the background, no batch is submitted, answers
age out and the game falls back, as below.

**Whose state.** A post carries the world endpoint of its tick, which is the world epoch, the timeline and
the tick, and the game has it from its world where it posts
([rule 3](../EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6)). Every answer carries its post's endpoint back.
The water's committed state has an endpoint too, the one its last submitted view committed, and the seam's
state record compares the two at each asking. Ticks are not compared, so a restore that lands on the tick
number the old timeline had reached is still another world. A post is answered only when the state exists
and its world epoch and timeline are the post's. Otherwise the water makes **no answer**: no batch for that
post, and nothing marked as made without state. That is so before a world's first submitted water view, and
after a restore, a new world or a replaced device until the first view of the changed world is submitted.
A marked answer was the other choice, and it would hold nothing a game lacks. Every layer but the long
waves is frame state, the long waves are shaped by the map's products on the device, which are frame state
as well and which a restore can change with a body's stage, and the map and the long waves are what the
fallback already gives from the game's own map.

- **What the float gets.** Until an answer of its own timeline reaches it, a float gets the fallback below,
  the conformance model's map and long waves, counted as it is when an answer ages out. The first view of a
  changed world is a [full frame](#time-content-functions-and-state): it resets the wake to calm and the foam
  to none and commits the state on the new endpoint. The asking of the next advance answers, and the
  answer arrives one to two ticks later as any does.
- **A post asked before that view** is not dropped. It waits in the mailbox as a post does for any batch
  not yet made, and the first asking after its world's view answers it with the rest, carried as any late
  question is. If it passes the maximum age first it expires and is counted.
- **The former timeline.** The drain is the gate. A game drains on the endpoint of the tick it is
  advancing, which it has from its world as it has for a post, and a drain hands the game only answers
  whose world epoch and timeline are that endpoint's, which is C02's check made where the game takes the
  result. The drain does not wait for a post to tell it the timeline changed. The island drains,
  integrates its floats from what it drained and only then posts, so the first drain of a restored
  timeline comes before that timeline's first post. A result of the former timeline published a tick
  earlier is young, and its body ID and generation can still be live. That drain hands it to no one, and
  the floats take the fallback on that tick. Age is the wrong test here: the result of a timeline
  abandoned this tick is zero or one tick old and is another world's water. The mailbox serves one world
  epoch and timeline, the one it was last drained or posted on. A drain or a post on another makes it
  drop what it holds of the former: posts no batch has taken, and results published and not yet drained.
  A batch of the former still in flight is dropped when its map completes. None of them reaches the game
  at any later drain.

Results come back through a ring of mapped buffers one to two ticks later. A result older than the declared
maximum is unavailable, and the game falls back to the conformance model in `thrum-water-model` (the map, and the long waves at the body's gain:
on a lake, level water with its current)
and counts it. A hitch ages answers the same way: in a tick whose drain brings a body no newer result, the
mailbox hands the game the last one again, once, carried to that tick, until it passes the maximum age
([the held answer](#a-surf-view-a-running-game-can-afford-wp21)). No path waits on the GPU: a blocking map or poll is a defect,
and a counter proves there is none. The contract is the same where the dispatch makes cuts: with every float
of the example in the breakers of a gale, answers still reach the game one to two ticks later and none grows
older than the declared maximum. The maximum age is what a hitch may cost and is not the delivery. A query
whose answers in surf arrive later than two ticks, tick after tick, has failed the contract whether they age
out or stay inside the maximum, and so has one that holds the frame while it works, whatever its answers
([risk 32](#risks)). WP19.3 reads one to two ticks as nine answers in ten, in the breakers and in open water
beside them, and leaves the tenth to hitches. The proof is the example's eight floats, 48 stations; 2,048
points under thrown crests at once is the capacity and is not claimed.

Inputs travel with the tick page: the game puts its body records, impulses, stages and wind in its page, and the scene hands them to the water, the query's points to its tick pass and the rest in `upload`. Results return through a mailbox the game drains at the start of a tick.
Query capacity comes from the profile and the capability record. A request over capacity is refused whole, by
body in ID order, counted and reported.

**Where bodies are integrated.** In the game. The engine owns the query and the wake source; the example scene
owns hydrostatics, drag, thrust and the rigid-body step, as game code, until Thrum has a physics owner.

#### Displacement from the loaded shell

A boat's painted stripe has no role in the force law. One outward-wound shell
describes the launch for drawing and for loading. The reusable
`thrum_water_model::DisplacementCurve` prepares displaced volume V(h) in local
metres. With Y up, the flux of (0, y − h, 0) through the submerged shell gives
the enclosed volume. The cap at h contributes zero. Integrate the positive
depth of each triangle analytically, including the two partial cuts. Reject
open edges, inconsistent winding, non-finite coordinates and decreasing volume.
The author still supplies a simple solid.

Use 256 vertical intervals. Linearly interpolate the two adjacent volume
samples and integrate that same segment for potential energy. Preparation
costs 257 values and prefix integrals per hull, about 4 KiB plus temporary
triangles and the edge check. Sampling a station has constant cost, independent
of the number of hull triangles. Solve for V = mass / density once. The
local slope A is the waterplane area, so the damping scale uses V/A. The
first moment of depth is the integral of volume. Dividing by V locates the
upright centre of buoyancy below the waterline.

At 3,600 kg and the interaction solver's 1,025 kg/m³ the launch needs
3.5122 m³. That places still water 0.378 m above the station origins and
0.838 m above the keel datum. The former 0.52 m offset enclosed 4.4915 m³.
The game shares the normalized immersed volume equally between the six
stations at their respective heads, and uses the same fraction for wetted
drag up to its cap. Righting uses the loaded vertical arm. The inertia box
uses the keel and deck, independent of the waterline. The mooring float
retains a constant-area spring. The station model approximates pitch and
roll. It does not integrate a new tilted polyhedron or solve planing lift
at every tick.

#### Craft contact in a head sea (WP31)

Each of the craft's six stations feels vertical drag from the difference between the speed of the
encountered waterline and the station's own vertical speed. In a head sea, forward travel down a
wave face can make that waterline fall faster than the water falls at a fixed point. The wetted
keel must supply enough downward drag to follow it at 15 m/s. Bound the impulse from a steep wake
while retaining damping against the hull's own vertical motion, powered steering and
buoyancy-dependent righting. WP5.4's keel geometry, contact measurement, fleet and query cadence
define the comparison.

The restoring force depends on submerged volume. There is also a momentum cost to
replacing water under the moving hull. Model one displaced mass passing the
hull per transit. For horizontal velocity relative to the water at a station,
resolve the components along the hull and across the beam. The transit frequency
is the length of `(fore / L, side / B)`, with full length L and full beam B.
Use the same bounded displaced fraction as horizontal drag. The additional
resistance per unit body mass is the station's share of that fraction times
the transit frequency, divided by `1 + |slope|²`. This last term projects the
vertical speed difference onto the water normal and the impulse back onto the
vertical. It suppresses impulses from a near-vertical wake face.

Apply this resistance to the same bounded encounter rate minus the station's
vertical speed as the still-water damping. Include the same coefficient in
the positive external work ledger. At a fixed waterline the contribution is
dissipative. It vanishes when dry or moving with the current. No force
constrains the hull to remain attached. The model applies only to the launch.
The floats and the single pressure source keep their previous roles. The
[gale replay](../../../.orchestrate/evidence/CLOUDS/crossing-light/gale/README.md)
compares the two laws at a steep crest with the new displacement held fixed.

### Interaction waves

Interaction waves are what bodies and impacts raise on any water: a hull's wake, the rings from a dropped stone,
the lap round a float. The sea design called them the wake, after their first source, and the text below keeps
the word. They are that design's operator with five things added, so that it holds on water that has a bed, a
shore, land in it and a current. They live on still water; the swash is the ambient waves' alone.

**The update at depth.** On water of uniform depth `d`, a wave vector `k` advances by

`h' = cos(ωΔt) h + (D/ω) sin(ωΔt) φ`, `φ' = cos(ωΔt) φ − (g/ω) sin(ωΔt) h`, with `D = k tanh(kd)` and `ω = √(gD)`.

`D` is the depth's own coefficient as well as its frequency, and the pair is a rotation: its determinant is 1 for
any `Δt`. Deep water is `D = k`, which is eWave's equations 19 and 20. Putting a finite-depth `ω` into those
equations and leaving their `k/ω` is not a rotation, and grows a 2 m wave on 0.25 m of water by 9% a second
(part H). At `k = 0`, `h' = h` and `φ' = φ − gΔt h`.

**The depth ladder.** Depth varies across a window, so each level has a ladder of depths a factor of two apart,
which ends in the deep operator `D = k`: for the near level 0.25, 0.5, 1, 2 and 4 m and deep, and for the far
level 1, 2, 4, 8, 16, 32 and 64 m and deep. The deep operator serves all deeper water: 8 m is deep for the near
level's waves and 128 m for the far level's. A step transforms the state once and transforms back once for each
ladder depth that brackets a depth present, and each cell takes the blend of the two outputs that bracket its
own depth, with weights linear in the square root of depth. Below a ladder's first depth a cell blends that
output with the **rest operator** (`h' = h`, `φ' = φ − gΔt h`), linear in depth; it needs no transform, and it
slows a wave to a stop at the waterline. No depth falls outside a ladder: a window that holds 0.125 m shallows
and 10 m of water uses the rest operator, the first depth and the deep operator on the near level, and the
rest operator and the depths from 1 m to 16 m on the far level. A window over deep water has one operator, and its step is eWave's.

The blend is the selected operator, and part H measures it as such:

| Measured | Result |
|---|---|
| Each wave vector on uniform depth, from a level's first depth to deep, over the level's band, steps of 1 and 8 ticks | Phase speed within 2.1%, group speed within 4.4%; never grows; loses nothing a second at 1 tick and under 0.2% a second if every step were 8 |
| Far level between 0.25 m and its first depth, 1 m | Phase speed within 4.2%, group speed within 12%, worst for its shortest wave, 12 m |
| Height and potential fields, a 6 m packet up a beach of 1 in 10 from 6 m of water | The packet stays within 0.7 m of the true group speed's ray over 60 m, down to 1.3 m of water; the sum of squared height rises 8% as it shoals; 2.4% of its energy comes back from the shore |
| Fields, a far window holding 0.125 m shallows and 10 m of water; 30, 60 and 100 m packets across the 10 m part | Within 3.9% of the true group speed |
| Fields on rough beds with dry patches, 120 s, undamped, steps of 1 and 8 ticks | The sum of squared height never passes its start |
| The beach run in steps of 8 ticks against steps of 1 | 0.3% of the gauge's RMS height |

Below a level's first depth the speed is not claimed. There a wave is damped at a rate that rises to the
waterline, which is how it dies at a shore. The ladders and the weights are the physical profile's.

**Dry ground and regions.** A transform is a convolution over the whole window, so it carries a wave across
land, and setting the land's cells to rest afterwards does not take back what it wrote beyond them: a 2 m bar
in 4 m of water passes 3.2% of a pulse's peak, where open water passes 24% (the design review's case; part J).
So each **region** of a window, its still-water cells joined through still-water cells of that window, is solved
alone: its cells are transformed with every other cell at rest, and only its cells are kept. Between two regions
nothing passes, exactly (part J: 0). Regions are labelled from the map on the CPU when a window moves or a stage
changes; the map is content, so nothing is read back. From WP48 a label set is prepared ahead of the tick that
uses it ([the rule](#labelling-leaves-the-tick-that-uses-it-wp48)). A cell that is not still water holds no wave.

A **solve** is one region at one ladder depth. A level's step makes at most the profile's count of solves, 16 in
the first profile. Regions are admitted in order: the one that holds the named body, then the others by their
latest source. A region that does not fit is at rest, and its sources are refused, counted and reported.

Inside one region thin land shadows waves but does not stop the transform, a declared approximation. Part J
measures its size in one set of cases: a 1D section, one Gaussian pulse of 0.5 m scale raised 4 m from the
land, and the largest height beyond the land in the next 10 s. There, land with 4 m of water at its foot passes 3.2% of
the pulse's peak at 2 m wide, 1.4% at 4 m and 0.03% at 8 m; with 1 m at its foot, 0.3%; and with a beach of
1 in 4 or gentler on each side, under 0.2%, because shallow water's operators reach only as far as it is
deep. These are examples of the leak's size at a spit, a pier or a rock, and not a bound for every obstacle,
source and length of time. Two waters that land separates share nothing, exactly. That a wall reflects is not
promised.

**Current.** Each window takes the mean current of its wet cells, and its waves are carried by it exactly, as a
phase shift for each wave vector in the same step. The difference between a cell's current and the window's mean
is not carried, a declared approximation that `RIVERS` judges on running water.

**Impulses.** Beside the bodies' reaction forces, a game posts impulse records: a place, a vertical impulse, a
radius, a tick and a stable ID. Each is added as pressure over its footprint for one step. A dropped stone is
one; `RIVERS`' plunge and `PUDDLES`' drops are the same record. Records over the profile's capacity are refused
in ID order, counted and reported.

**State.** Two levels of 256², with cells of 0.25 m (a 64 m window) and 2 m (512 m), each holding `h` and `φ`.
The far level owns wavelengths above about 12 m and the near level the rest, through complementary filters on
the source. A level never holds a wave from the other's band.

**A step of *n* ticks.** For each region: transform, add half the step's impulse, apply the update for `nΔt` at
each ladder depth, add the other half, transform back and blend, and damp a border one eighth of the window wide
by its per-tick factor to the power *n*. The border absorbs what reaches the edge, so nothing wraps. The impulse is the body's pressure summed along
its path over the step, placed in Fourier space at exact positions, so a wake neither stair-steps with the cells
nor bunches where a hitch ended.

Free propagation on uniform depth is exact for any step, and the table above bounds the blend's. Two additions are approximations that grow with the step: the impulse split
around the rotation is second order in the step, and the border treats a wave that crosses it during the step as
if it had been there throughout. Part A measures them on a hull at 6 m/s against the same run stepped tick by
tick: one 8-tick step differs by 0.16% of the field's RMS height, a hitch of 8 ticks every second by 0.6%, and the
same with the pressure held at the body's last place by 3.4%, which is why the impulse follows the path. At 16
ticks the figures are 1.4% and 4.9%. Hence the catch-up bound of 8.

**Windows follow the craft, not the camera.** Each level is world-anchored and shifts by whole cells, 8 or more
at a time from WP48, with the
craft held ahead of centre so most of the window lies behind it. Two players looking in different directions
would get the same forces. The finished scope has one window set, around the body the game names, on whatever water it is.

**The source is the body's own reaction.** Each tick a body record gives its pose, velocity, a small map of its
wetted footprint in hull coordinates and its bounding box (both registered once), and the vertical force the
water put on it in the game's last step. The engine spreads that force over the footprint as pressure. The
amplitude is therefore the body's weight at rest and its load in motion: a physical input, with no gain to tune,
the same at any grid size (C09's reaction, returned once). Body records over the profile's source capacity are
refused in ID order, counted and reported.

**Short waves from the bow.** A powered hull with a measured waterplane may
post an `interaction::Entry` each fixed tick. On each side of the entry curve
below, integrate the positive normal speed times the length element. Its
first moment locates the centre of incoming volume. Integrate half the
density times the cube of that speed over the same elements and one hub
depth. The sum limits both shoulders together to the smaller of this power
and 1/32 of the dissipated horizontal drag power. Divide it between them
in proportion to their incoming power. This allocation is additional to the
film's third and eighth. Hub depth, the allocation and the length scale
are closure assumptions. The two sides feel different entry in a turn.

Each side accumulates that work while the centroid travels one diameter
relative to the current. Here the Gaussian radius σ is one third of the
immersed half-beam. Stagger the sides by half an interval and rotate
successive axes by the golden angle in hull coordinates. This represents
unresolved overturns. The wave solver receives one pair of equal and opposite
vertical impulses at ±σ along the axis. Together they occupy one impulse
slot, sample one region and add no net vertical impulse or impact spray.
In Fourier space their difference costs one sine per bin on emission.
Repeating a tick cannot spend the work twice. Breaking contact clears it.

A single Gaussian of integrated impulse J at rest in deep water has
kinetic energy `J² / (16 √π ρ σ³)` by integrating
`k exp(−k²σ²) J² / (2ρ)` over horizontal Fourier space. Use the triangle
inequality to limit four times this value to the accumulated work. This
bounds the isolated input from rest. Interference with existing waves can
either add or remove energy. The short waves ride on the submitted field.

**Entry at the six force stations.** Before moving either launch, add the
contribution of both hulls' prescribed pairs to the distributed pressure
head at the previous endpoint. A render readback would make roll and
pitch depend on presentation. Project the same input analytically in
deep, unbounded water, carried at the local current. For one lobe with
integrated downward impulse J, let s² = σ² + Δx²/6 include the variance
of the near window's linear interpolation. At range r and elapsed time t,
put R = r/s, T = t √(g/s) and u = √(ks). The surface response is

`−J / (2π ρ s³ √(g/s)) ∫ 2u⁴ exp(−u⁴/2) J₀(u² R) sin(u T) du`

over positive u. J₀ is the angular mean of the Fourier phase. Subtract
the response of the opposite lobe. Use the midpoint of the emission
tick and the solver's 0.997 decay each tick. This is free surface height
only. Damping keeps the incident encounter velocity.

The two axes of one shared 193² table run from 0 to 24 by eighths.
At setup integrate up to u = √6 with 64 radial and 48 quarter-circle
samples. Fade out the last fifth of each axis and retire old inputs.
Keep at most 192 pairs per hull. Distance rejects are a dot product
before the two bilinear samples. The table costs 291 KiB and no extra
device work. The projection omits shore loss, source refusal, finite
depth, hitches and window boundaries. It estimates the load only. The
submitted solver still owns water height and velocity for pictures and
queries. Check the first crest against that solver and both hulls'
stations against independent probes throughout the crossing.

**Horizontal motion.** Take centred differences of the submitted surface
potential at the four surrounding nodes and interpolate in space and time
like the wave slopes. Add this horizontal velocity to the body query,
encounter, film transport and the flow that carries its pattern. A static
dent carries no flow. Only readers needing velocity sample the second
channel, a further twelve node reads per active level and endpoint before
any reuse of the height loads. No extra field, pass or readback is needed.

**The static dent.** A pressure patch at rest settles to a dent of depth `p/ρg` under the hull: the hull's own
displacement. A body that read that dent as the water level would sink into its own hole. So the query adds
`p/ρg` of the asking body's own patch back at its points. At rest the body then reads the undisturbed level, and
in motion it still feels its own bow and stern waves, and every other body's wake unchanged.

**What the reach means.** Waves shorter than about 12 m exist only in the near window, some 30 m behind the
craft; longer ones reach about 250 m. Beyond that they fade through the border. This is the water decision's
sizing, stated as a limit ([plan](PLAN.md#open-for-the-human)).

### Whitewater

Foam is transported material, never a function of the present wave shape. It is held as four stocks, because a
viewer sees four things: white water, the lace it ages into, pale water where air is still under the surface,
and the smooth ribbon a hull leaves. The four are channels of one texture, so they cost what one would. Broadsides
arrived at the same four, and its spike passed the two rules marked below.

**Stocks**, per square metre, on two camera-following wrapping levels (0.25 m and 2 m cells): submerged air,
fresh film, aged film, and slick. Fresh and aged film are shares of the surface, and their sum is the cover,
between 0 and 1. Slick damps the short-wave roughness under it.

**Transfers and sinks.** Material moves between stocks only along one chain, each link on its own lifetime:

| From | To | Rule |
|---|---|---|
| Submerged air | Fresh film | Air that reaches the surface whitens it once, at the water type's yield, bounded as a birth is. Air that surfaces under full cover is lost |
| Fresh film | Aged film | Rupture: everything fresh film loses, aged film gains |
| Aged film | Nothing | The chain's sink |
| Slick | Nothing | Slow decay. Slick is fed only by births |

So a recipient rises with no cause running: aged film grows out of fresh film, and fresh film out of submerged
air, before either falls (part D: from fresh film alone, with lifetimes of 6 s and 20 s, aged film reaches 0.53
after 6 s). What cannot rise without a birth is the inventory, fresh plus aged film plus the yield times the air.
With the source off every stock ends at nothing. The chain is linear between births, so a step of any number of
ticks has a closed form, and one long step equals many short ones to rounding.

A step of *n* ticks is the elapsed time, once. Transport keeps what it moves, and that is all that is kept:
the sinks, the transfers and the births still act for the whole `nΔt`, one time. A patch of aged film that
drifts through a hitch arrives holding what those ticks stepped one at a time would leave it, less than it
set out with, its ageing neither frozen nor applied twice. WP7 tests a hitch that way.

**Births come only from booked causes**, as bounded rates `dc/dt = r(1 − c)` integrated exactly over the tick:

- *breaking waves*: where the Jacobian of the summed displacement falls below an onset. The onset is biased short
  of the Stokes limit (the spike found that the physical limit almost never fires on a height field), and the
  rate follows the swept-front rule, so one passage of a breaking crest leaves cover behind it;
- *wake breaking*: the same criterion on the wake's displacement;
- *hull contact*: along the footprint's edge, from the body's speed relative to the water, its current
  included, so a post standing in a current foams as a hull moving through still water does;
- *the stern ribbon*: behind the footprint, from the power the body lost to the water, which the game's own drag
  supplies in the body record;
- *the shallows and the swash*: where the depth holds a wave layer's height ([gains](#waves-on-a-body-gains)),
  at a rate in proportion to the power the limit takes, and only where the point is wet now. So foam forms
  through the band where waves die, up to the top of the swash. There is no threshold: a lake's small waves
  lose little power and make little foam, in that proportion, and a calm makes none.

**Propeller wash.** A powered hull can post its actual horizontal thrust and a submerged hub depth
with the same tick's hull input. The example uses the governor force in newtons, the mean waterline at
the two aft stations and a hub a quarter draft above their origin. An unpowered or moored hull, a dry
hub and an absent page impart no jet. A current can still shed foam from a post or a drifting hull.

Take a round Gaussian jet and its image above the surface. At distance `s` astern along the reaction
to the thrust, its radius `b` grows from a quarter of the half-beam by `0.14 s`. Let `U` be the positive
axial through-water speed, `h` hub depth and `c = exp(−2 h²/b²)`. Integrating both jets over the wet
half-plane gives the equation for the positive peak speed `q` of one jet.

```text
|thrust| / (ρ π b²) = U q + (1 + c) q² / 2
```

The cross term accounts for the two jets overlapping. Sample their sum at the free surface, matching
the cell footprint's transverse variance and preserving the line integral. That velocity carries the
existing foam stocks. Use the loss per metre of the slip power estimate `|thrust| q / 2` for entrainment.
The same Gaussian weights the birth across the trail. Use 320 J/m² for the area of disturbed film. Treat fresh film and slick as
coverage and the air stock as a gas volume per unit area. As in the bore, reserve an estimated
6.5% of the dissipated power for lifting water as air enters it. A full stock has 0.12 m of air
per square metre at mean depth H, so it costs ρ g H × 0.12 J/m². This gives a rate of 0.0277 air
units per swept area, before saturation, for the jet and the bow and stern sources below.
The conversion and the 3.5–5 m taper are near-field approximations. The ordinary material
step owns saturation, diffusion, transport limits and decay. The pressure solver still owns water height.
The propeller model omits blade swirl and deep return flow. It applies no second hull reaction.

**Flow along a powered hull.** Contact, the bow sheet, spray and the jet share one
waterplane. The default half width in half beams is 1 − x³ forward and 1 − 0.19 x² aft
where x is distance from midships in half lengths. A caller with a measured
`foam::Waterline` supplies the transom half-width T, both half areas in square
metres and the angular speed about Y. One more four-float vector per hull carries
the two shape coefficients, T and yaw, 256 bytes across all 16 slots. A missing
or invalid measurement keeps the default. The fixed footer stays last.

The launch interpolates the three pairs of head measurements from the tick that
produced its thrust along the ribs of the same shell used for buoyancy. Integrate
the half widths by trapezoids, splitting the interval that straddles the middle.
Project onto the horizontal heading, keeping both areas and the velocity at the
new midpoint. This is a symmetric fit to the station readings. It cannot resolve
a separate breaking wave on one side or a dry gap under the middle of the hull.

Let A and B be half length and half beam. Fit each half independently. If D
is the narrowing to the end (B forward, B − T aft), use the width
`w = B − D ((1 − k) x² + k x¹⁰)`. The mean narrowing is
`D ((1 − k) / 3 + k / 11)`. Solve for k from the measured area and clamp to
the monotone family [0, 1]. Both sides of the fit meet with a common tangent.
The two streams aft start at the wetted corners, continuing the departing slope.
Remove the normal approach near the side while retaining tangential flow. This
moves the four stocks without changing the bulk query velocity or hull reaction.

At local coordinates (s, z) the relative velocity is (U + Ωz, V − Ωs)
for midpoint velocity (U, V) and yaw rate Ω. On the entry, integrate the
positive normal approach over both sides. The extra cost of yaw is bounded
by the integral of |Ω| (w |dw/ds| + s). Dividing by the total bound
`2 B max(0, U) + A |V| + |Ω| (B² + A²) / 2` places at most one third of
the dissipated drag power across the two bow quarters for a uniform incident
current. The two streams from the corners and the turning water between them share
another eighth of that power. The estimates use the same conversion as propeller wash.
The two fractions are model choices. The relative velocity, extent, applied thrust
and drag are supplied by the body. The speed-squared ring remains for unpowered contacts. Its swept
area, the stern ribbon and the downstream trail of a fixed obstruction use the same conversion from
disturbed area to air volume as the powered hull. Charging the area directly as a column of air made
an ordinary wader hide the bed under a thick sheet of whitewater.
Foam already afloat keeps its history through a change in power.

**Water returning to the transom.** Read the pressure depression d at the
centre of the surveyed stern. Bound the speed of a parcel falling into the hollow by the
approach speed U relative to the ambient current. With V = min(U, √(2 g d)), the horizontal
travel during that fall is L = U V / g. Take B as the smaller of L and the wet half-width.
Omit the turn for a dry end, a non-positive U or no depression.

For s metres aft and y across the beam, use the stream function

```text
ψ = y (U + V s/L) exp(−((s/L)² + (y/B)²)/2).
```

The added surface velocity in the forward and transverse directions is (∂ψ/∂y, ∂ψ/∂s).
It cancels the centreline approach at a resolved stern and turns the water forward just
behind it. The flanks carry an equal flux aft in the unbounded model. Broaden both
footprints by the transport variance and reduce the amplitude by the area ratio. Truncate
with the existing near field. This carries the stocks and their visible pattern.
It adds no displacement, body load or stored velocity. Redirect (V/U)² of the stern power
from the exponentially decaying arms into a half Gaussian of scales L and B. Use the
local head at each spray parcel to split its speed between lift and spread in the moving
hull frame. These are closures for separated flow, without resolving the air cavity or
asserting a particular ventilation regime from speed alone.

**Light on disturbed film.** In a slick the former breakup multiplied down the area several times.
Give a procedural patch on ordinary water the transported sum of fresh and aged area instead. Four
scales of filtered noise split that area by rank. Condition the fill on the two coarse scales.
In the remaining distribution select a central interval with that probability. Thin patches
collect around the fine contours and the spaces between them close as more foam arrives. At
the pixel footprint subtract the two tails to integrate out unresolved variance. Turn the fine
slope across each ridge, smoothing the turn over the missing detail. The same field supplies a
bounded thickness variation relative to the occupied ranks. Two readings follow current, wind drift
and the near-field jet, each renewing at zero weight. Fade back to the ordinary pattern at the slick's
edge. A chart tracking a bend, a breaking sheet and a ranked photograph retain their own coordinates.

[Dierssen's field observations](https://www.frontiersin.org/journals/earth-science/articles/10.3389/feart.2019.00014/full)
motivate the existing thick and thin reflectances. A wet patch also returns part of the actual
reflected path, including a reflected hull. The interface bounds that term. Reduce diffuse light
by the same share. The angular share, 0.8 s renewal period, band sizes and thickness variation are
approximations. Local relief changes light without changing the mean level seen by buoyancy.

**Shore births with surf.** Book each layer's loss across the depth limit on wet support as in WP7.5, using
the transformed long-wave power as the long layer's input to the limit. The short layers keep their
distributed births. Long-wave loss also feeds distributed births at its wet source cells wherever that wave
has no resolved wet breaking face nearby. This includes swash where the section has faded and waves that
stay at or below breaking index 1. Even the builder's 40 m wave of amplitude 0.12 m loses power in 0.02 m
of water, where its crest wets the bed and its breaking index is about 0.62. It can leave a light wash of
foam that rides up the sand and strands as lace on the retreat.

Where the same wave has a resolved wet front face above index 1, use the section's phase and shape to move
a share of the long-wave birth to that face as fresh film, with a share as submerged air in the wet column
under an actual thrown lip. A bore with a wet front and no lip takes only the face share. Blend the moved
share in from zero at index 1 and back to zero as the bore decays into the swash. The final sheet supplies
wet support and the advancing swash carries the stocks the bore leaves there. The birth budget still
comes from wet lost power. Use a bounded local footprint on the existing foam grid and weights that sum
to one including the share retained at the source. If the face or lip
is unresolved or dry, keep its share at the wet source. Reuse the surf samples and the existing foam step.
Each wave keeps the area-integrated birth budget WP7.5 assigns to its wet lost power before stock saturation
and ageing. Calm, omitted waves and dry columns contribute zero shore birth. The face width and air split
are visual tuning for WP13.7.

`RIVERS` books two more through the same rule: the height a chart's flow loses, and a fall's plunge.

A cause that loses no power makes no foam. That is what keeps a calm sea and a hull at rest clean.

**Transport.** Stocks move with the surface drift, which is the map's current, the wind's and, on a beach, the
swash sheet's (below). They gather where the drift converges, up to full cover, past which film is lost as
surfacing air is, and spread down their own gradient with a diffusivity that dies with the turbulence that made
them. This is the dispersal the bar gets from a feedback blur, as a physical term. Drift is followed along the
flow for the whole step and spreading is a kernel as wide as the step makes it, so a step of up to the catch-up
bound stays stable. The step keeps what it moves: what leaves one place arrives at another, so foam pushed to
the edge of the water is not lost there. Foam on ground the water has left stays where it is and ages out; on
sand the waves wash, [the film](#the-surface-and-the-frame-contract) shows it as lace until the sheet returns.
Beyond the far level the surface uses the erf coverage estimator from the cascades' Jacobian moments, so
whitecaps continue to the vista without state. A distant beach takes the cover that the same wet lost-power
birth would hold in steady state, including long-wave loss below breaking index 1. The estimator uses the
distributed source and hands over across the window blend, so a distant beach keeps its surf line.

WP20 replaces that steady-state estimate on breaking shores with the history of the passing fronts.
[Breaking surf seen from the beach](#breaking-surf-seen-from-the-beach-wp20).

**WP13 surf inspection.** Use the island's 1 km offshore view to judge whether the exposed beach still shows
a line of surf entirely beyond the foam windows. For the handoff, choose a separate fixed camera position
and aim it so the same active breaking front is visible both where simulated foam contributes in the coarse
window's outer blend and beyond the outer edge, where the distant estimator supplies the foam. Record where
the grid edge falls relative to the front so the reviewer can look for a seam or a sudden change in cover
at that location through the sequence. Match both views and their trade-wind settings on Chrome and portable
Metal.

**The swash carries foam.** The original uprush model covers the advancing sheet. Between the line the
waterline draws back to and the line it runs up to, the sheet's thickness (surface height less ground height)
rises and falls at each place with each wave. While
it rises at a place, a line of equal thickness travels over the sand toward thinner water, at the rate of rise
divided by the slope of the thickness. At the sheet's edge that is the waterline's own velocity. The foam's
drift gains that velocity wherever the point is wet now and the sheet is rising: never more than
`√(g · swash depth)`, at full weight on the shore margin, and fading to nothing at the depth the waterline
draws back to under a regular wave of the held height. While the sheet falls the drift gains nothing: the water
drains from under the foam and leaves it on the sand. So each uprush pushes the foam in its path up the beach,
gathered toward the sheet's edge, and leaves it at the top of the swash and on the sand behind, where it ages
out. The carriage is a function of the surface model alone, its height's rate and slope and the bed's, so
`thrum-water-model` has it, and it needs no state of its own.

In the uprush-only spike with no wind and no current, parcels laid between the draw-back line and the still waterline end within 0.1 m
of the run-up line in three waves, on beaches of 1 in 4 and 1 in 10 and in seas of 0.16 to 2.1 m; on a beach
of 1 in 30, where the bound holds the drift, they are 92% of the way there. Under two wave trains a parcel
ends 1 cm from the waterline's highest reach. On 0.25 m foam cells a patch laid at the still waterline
moves 3 m up a beach of 1 in 10 in three waves and keeps all its foam, in steps of 1 tick and of 8, while its cover stays under the cap; where carriage piles foam past full cover the cap is a sink, as it is everywhere. With the
drift of the current and the wind alone it does not move (part M). Declared approximations: the carriage runs
across the lines of equal thickness, so waves that arrive at an angle carry no foam along the shore; the
backwash carries none back; on a step of several ticks the sheet's drift is taken once, at the step's middle;
on the far level, whose 2 m cells are as wide as a swash, the carriage is not resolved and foam lies where it
was born; and seaward of the draw-back line nothing carries foam shoreward. A bore's white front travels
because foam is born along it, and what it leaves behind stays until the swash takes it.

On prepared breaking shores WP20 extends this model to the falling sheet. Its
[backwash and shore grid](#breaking-surf-seen-from-the-beach-wp20) carry residual film between arrivals.

**Appearance.** Coverage thresholds a ranked pattern, so thin foam is lace and thick foam closes. The pattern is
sampled by stochastic patches, the change that removed the stamped repeat. The pattern is a cooked 2D product
the game supplies through a `CONTENT-LOOP` lease, following `examples/v1-game/src/lent`. The water draws the
shore film in its own pass.

**How much of the spike's open look work is inside S4.** Judged against the bar: caps with a bright core and a
feathered edge are inside, because flat white cutouts do not read as whitecaps. Pale water over submerged air
under and behind foam is inside, because it is most of how the bar's wake reads. A trail that widens and thins is
inside, as the dispersion term. WP30 follows the wind-aligned streaks left by ageing open-sea whitecaps.

### Optics

The water composes C08's ordered segments itself, in one pass, in physical units, the same on every body:
`L = T_air · (R · L_reflected + (1 − R) · (S_water + T_water · L_behind)) + S_air`.

- **Air.** `ATMOSPHERE`'s aerial `(T, S)` from the camera to the surface point, applied once.
- **Reflection.** A provider slot. The environment product is always present: the filtered sky around the
  reflected direction at the roughness the slope covariance gives. Where a body of water has
  [a mirror view](#mirror-views-scenery-the-camera-cannot-see), a reflected ray reads that and then the
  environment. Where it has none, the ray is traced on screen: against registered bodies first where it finds
  one, then against the copied scene where the water is still enough to show it. Where the device traces rays
  and the Reflections setting asks, [a ray](#reflection-by-ray-wp39) is the first provider and the others follow
  it (WP39).
- **The Sun.** The true Sun through the air, times the cloud factor once, into a microfacet lobe whose width is
  the slope covariance. Glitter, and its path at low Sun, come from the sea state and not from a texture.
- **Water.** In-scatter from the water type's absorption and backscatter (a game table, one row a
  body of water), lit by the same Sun and
  sky. A thin crest seen against the Sun passes light through. The bed, and a body under water, are seen through
  `T_water = exp(−c·d)` per channel along the refracted path, so it tints and fades with depth.
- **Exposure.** The lent scale multiplies `L` once, as the water writes its colour, as the forward pass does.

**Joined puddles.** When a flooded sill joins clear and muddy water, a cell label alone gives their
visible boundary the steps of the grid. At a change of water type, draw extinction, backscatter per metre
and bed tint with quadratic weights over the cell and its eight neighbours. Renormalise over wet cells
at the same displayed level. A diagonal must have a wet path around the corner. Preparation marks these
edges in the label word so the rest of the sheet keeps one material lookup. Bed, levels, drainage and
the query keep the exact labels.

**Puddle edges.** The film is drawn before the puddle, which grades its coverage over up to 9 mm of
water at the contact. Within that width keep the adjacent ground's film response under the graded
sheet. Only the uncovered fraction shows it. The material and point query still read full pores and
zero surface store under water.

**Light down the water column.** The refracted path starts at the surface.
With length `s`, depth gain `z` and `m = z/s`, water sees the incident light
fade as `exp(−K m x)` at position `x` along the path. Light scattered there
returns a factor `exp(−c x)`. With surface source `J₀`, integrating gives
`J₀ (1 − exp(−c s) exp(−K z)) / (c + K m)`. This is the underwater lens
integral starting at zero depth and travelling down. The receiver still
takes downwelling once and the path back once. Use the same length and
depth estimate for both paths, including a moved gather sample. A steep
plunging face can lose sight of the bed. As the gathered path approaches
the sight limit, fade its transmission and scatter together. The missing
share takes the deep-water limit along the refracted ray, including where
the incident view crosses the horizon. Without a gather the default
water type takes the same limit at the Snell angle, using constant coefficients.
The open-sea comparison holds the two recipes within one submitted code value.
This adds arithmetic in the surface and falls fragments, with no additional
sample, binding or pass.

**Light in a wake.** Use the submerged air stock to mix bubble scatter into
`S_water + T_water · L_behind` before weighting by `1 − R`. The film then covers
a share of the interface, including its reflection. Airborne spray samples the
same direct Sun visibility as the water, at each parcel's own position. A fan
opens outward from the contact over its flight.

Use the same bubble population from either side. For radius 1.25 mm, rays through
a sphere with repeated internal reflection give a mean cosine of 0.689038 and
a backward fraction of 0.0232494. For a stock a, the vertical transport thickness
is τ = (1 − 0.689038) 3 × 0.12 a / (4 r), multiplied by 1 − exp(−h/H) up to
the first solid at depth h. H is the distance a bubble rises during the 2.4 s lifetime.
For F = 1 − exp(−τ) and b = 0.0232494 / (1 − 0.689038), approximate the return by
two opposite diffuse streams with a directed first interaction,

```text
R_air = (b F + 3 (τ − F) / 4) / (1 + 3 τ / 4).
```

The initial slope is b and the conservative diffuse limit is one. Attenuate the returning
irradiance on the incident and transmitted paths at a depth H (1 − exp(−h/(2 H))) / (1 + τ).
This interpolates between half the thin sheet and a full rise distance in dilute deep water.
The approximation omits horizontal spread within the plume. There is no second density
field or pass.

Freshly aerated slick carries short waves while the longer-lived slick continues
to damp incoming ripples. Use the transported air and slick as support, on the
existing clocks for foam moving with a current. Approximate the short waves by
three bands at 33, 17 and 8 cm. Each is a pair of height fields in quadrature
at `ω² = g k + (γ/ρ) k³`. For the cubic interpolation in `foam_grain`, the
height variance is `(26/35)² / 12` and either derivative has variance `26/175`
per unit cell. Hence the RMS angular wavenumber is 2.542 per cell. Rotate
the axes between bands. As the pixel footprint widens, carry the discarded
slope variance into the reflection and glitter covariance. The maximum variance
of 0.028 per axis and its partition across the bands are modelling choices.
These are material slopes on ordinary water. They add no height to the column
answer and leave a plunging sheet's own material frame alone.

**What lies behind and beside the water: one copy, and where it is read.** An open sea is optically thick and
empty: `L_behind` is zero except where a body is under the surface, and a reflected ray meets something other than
sky only at a body. A lake is neither. In its shallows the bed is what a viewer sees, and on a still day the far
shore is its reflection. So the water copies the scene only where a reader needs it, and reads it three ways.

*Thickness.* Where the copy holds the scene behind a water pixel, the water's thickness along the refracted view
path is measured to the copied depth. Colour then deepens with the real depth, the bed fades out where the water
type hides it, and the water thins to nothing at the waterline, which is the soft edge. Elsewhere the thickness
is the map's depth, and where there is no bed it is unbounded.

*What is copied.* Three readers, each with screen rectangles. The bodies a scene registers, each with a world box,
which the craft and floats carry in their body records. See-through water: the map's tiles whose depth is under
the water type's sight depth, where `T_water` falls below 1%. And the screen: while water still enough to mirror
is in view and has no mirror view, for the scene's reflection, and while the lens is
[admitted as under water](#under-water). On an open sea with no body on screen and the camera above it that is nothing, which keeps the sea
design's economy on a tile GPU. Where shallow or mirror-still water fills the view it is the screen, and the copy
is then `EFFECT-GRAPH`'s refraction copy in all but name. Opaque geometry outside every rectangle is neither
reflected nor seen through the water, and takes the environment.


*The source.* Before the surface pass, a gather pass copies opaque colour and linear depth inside the union of
those rectangles. A registered body's **source rectangle** is the screen bounds of its box, padded by the
filter's reach. Nothing else is copied, and with no reader on screen the pass does not run. Scene depth cannot be sampled in the pass that writes it, which
is the second reason the gather is its own pass.

*The receiving region.* The sea pixels that can show a body are not the body's own rectangle: a reflection lies
below the waterline, outside the silhouette. Two world volumes bound them, with the body's level at height 0,
`a` the largest surface height the sea state gives this tick, `θ` the slope allowance and `ℓ` the reach (below):

- *reflection:* the body's box, extended down to `−(top + 2a + 2ℓ sin θ)` and sideways by
  `2(top + a + ℓ sin θ) sin θ`. A pixel shows a reflection exactly when its view ray, continued through the
  surface, passes through the body's mirror image in that pixel's tangent plane, and this volume holds every such
  image for a surface point within `a` of the mean level and a normal within `θ` of vertical;
- *refraction:* the slab of surface heights over the box, grown sideways by `d · tan(48.8° + θ)`, where `d` is
  how far the box reaches below the highest surface and 48.8° is the largest angle a ray can take into water.

The screen bounds of both volumes are the body's **receiving rectangle**; a volume that reaches the camera's
plane takes the whole screen. The rectangles are computed on the CPU each frame and mark a coarse screen mask of
which bodies each part of the screen may show. On a calm sea a receiving rectangle is the body and its mirror
image, two to three times the body's own; in a gale it can be most of the screen. What stays bounded there is the
work in it, not its area.

*The mapping.* Where the mask marks a body, a sea pixel tests its reflected ray and its refracted ray against
that body's box. A ray that misses the box does no more. A ray that meets it is marched across that segment
only, in screen space against the gathered depth, for a bounded number of steps. A hit reads the gathered colour
at the hit's own texel, which lies inside the source rectangle because the hit is on the body. A miss, a hit off
the screen, and a sample whose depth is not inside that body's box give the body no part in the pixel: a
reflected ray carries on as [one colour by one weight](#one-colour-by-one-weight) composes it without the body,
and a refracted ray shows the water alone.

*The bounded approximation.* A reflected ray is followed for at most the reach, and a pixel whose normal tilts
past the slope allowance shows no body; each fades over its last quarter, so neither leaves an edge. The
first profile's reach is 64 m and its allowance 20°, and both are knobs. On a calm sea a body is whole in
reflection while the ray from the water to its top is no longer than the reach: a craft 3 m tall is whole out to
about 85 m from a camera 1 m up, 190 m from 6 m up, and 900 m from 40 m up. Only what the camera sees of a body
can be reflected or seen through the water, so a body's underside never shows; that is screen-space reflection's
own limit.

*The scene's reflection.* Where the water's slope variance is under the profile's mirror limit, a reflected ray
is marched in screen space against the copied depth, for a bounded number of steps over the reach, to the first
opaque surface it meets that is not a registered body. The march passes over a sample that lies inside a
registered body's box, so a ray that met a body is marched too and finds the scene beyond it. Rougher water
shows none of the scene: its reflection is a blur the environment's colour already gives. This trace can
reflect only what is on screen. It serves water that has no mirror view.

<a id="one-colour-by-one-weight"></a>
*One colour by one weight.* The copy supplies a reflection only in part: a ray's source may lie past the copy's
edge, past the reach or behind something nearer. How far the copy can be trusted is therefore a weight and never
a switch. A reflected ray meets at most two surfaces the copy can supply: the first registered body on it, found
in that body's box, and the scene's surface, found by the scene's march. A second body behind the first is
left out, a declared approximation. Each is one layer, with one colour and
one weight from 0 to 1, and every screen-space reflected ray ends as the layers laid in the order the ray meets
them, over the environment:

`L_reflected = mix(mix(L_env, L_far, w_far), L_near, w_near)`,

with `L_env` the environment product, and `L_near` and `L_far` the copied radiance of the nearer and the farther
of the two, each at the one point where the ray meets it. A surface the ray does not meet is a layer of weight
0. So a ray that meets the scene alone, or a body alone, ends as `mix(L_env, L_source, w)`, and a ray that meets
neither as `L_env`.

- *What lies behind a body.* The background of a body's reflection is whatever the same ray would show without
  the body: the scene's reflection by the scene's own weight, and the environment through what that leaves.
  A float at half weight in front of a green bank at full weight, under a blue sky, shows half float and half
  bank, and no sky. The same float before open sky, or on water too rough to mirror the scene, shows half float
  and half sky. So on still water a body's reflection thins into the reflected shore behind it and not into a
  rim of sky, and at sea it thins into the sky as before.
- *When the scene is traced.* The scene's march runs for every reflected ray on water still enough to mirror the
  scene, whether or not the ray met a body, because a ray may meet scenery in front of a body as well as behind
  one. It is left out or cut short only where its layer could not show. Where the scene's stillness factor is 0
  the whole march is left out. Where the ray met a body whose weight is 1, the march may stop at that body's
  point, since nothing farther along the ray could show. Up to the body's point it runs whatever the body's
  weight, because only the march can tell that the body is the nearer of the two. A ray that meets a rock at
  the water's edge at half weight, and behind it a float at full weight, shows half rock and half float.
- *One source for a surface.* However a surface's point is found (the march, a body's box, or the water map's
  bed where the ray meets mapped ground that a grazing march steps over), it is one point with one radiance and
  one weight. Two findings of the same surface are never laid one over the other, each under its own fade: a
  bank found by both the march and the water map is one layer and is counted once.
- *One weight for a surface.* Each layer's `w` is the product of factors that each run from 1 to 0 without a
  step, and reach 0 before what they measure runs out: how still the water is (the mirror limit for the scene,
  the slope allowance for a body); the ray's length, over the last quarter of the reach; how near the source's
  texel lies to the copy's edge, over a band there; how well the copied depth at the source agrees with the
  ray; and how near the source's texel lies to the outline of nearer geometry that hides it.
- *No switch.* A reflection's source moves abruptly only where the scene has an edge: an outline, a waterline, a
  shadow. A test of the copy (on it or past its edge, within the reach or not, visible or hidden, agreeing or
  not, found one way or another) acts only through the `w` of the layer it tests. It may end a ray, leave out or
  cut short a trace, or choose between two colours, only where that layer could not show on either side of it:
  where its own `w` is already 0, or where it is the farther layer and the nearer one's `w` is already 1. The
  two layers change order only where the body and the scene touch, which is an edge of the scene. So a
  reflection has no line, patch or step that the scene does not have, and the cure for one is a factor of a
  `w`, never a further case.
- *A hidden source.* Where nearer geometry hides the point a ray meets, the copy holds no radiance for it. That
  holds for the scene behind a body as for a bank behind a tree. What the water shows there is a guess, as it
  is in any shipped game's screen-space reflection, and two guesses meet this design, chosen by eye: the
  environment, which may be dimmed as the occluder would dim it; or the radiance of the nearest visible point
  of the same surface, ground for ground, with `w` falling with the distance it is carried. Either comes in
  through that layer's `w`, over a width that leaves no outline of the occluder in the reflection. The
  occluder's own colour is never carried onto what it hides. The guess is judged by eye and held to no
  reference, and [the mirror view](#mirror-views-scenery-the-camera-cannot-see) replaces it.
- *Cost.* The factors come from what the march has read and a bounded number of further depth reads, spent only
  where a source lies near something that hides it. Both traces run only for a still-water pixel inside a
  body's receiving rectangle, each within its own bound of steps ([risk 8](#risks)). There the scene's march
  runs to the body's point at least, and beyond it only where the body's weight is under 1, so a fully trusted
  body saves the march behind it and never the march in front of it.

*The scene through the water.* A refracted ray that met no registered body reads the copy at its own pixel, moved
by the surface's slope in proportion to the thickness, and keeps the unmoved pixel when the moved one is nearer
than the water. The bed is then `L_behind`, by the same conversion as a body's.
At a crest the incident ray can look horizontally across the water to dry scenery. Below the same 0.08
downward component used to bound the column length, ease from the gathered bed to the column without a
hit. The bed light, path length and descent reach that limit together at the gather's 5 mm tolerance.
Plunging surf uses its existing deep column there. Traced bodies and puddles retain their contact paths.

**What the gather holds.** The scene target does not hold radiance. The forward pass wrote
`(T_c · L_body + S_c) · E` there, where `(T_c, S_c)` is its aerial transport from the camera to the body and `E`
the exposure scale. Used as `L_behind` or `L_reflected` as it stands, that colour would be exposed twice and
would carry the camera's air into a second air segment. The gather undoes both as it copies, with the lent
operations that wrote them:

`L_body = max(colour / E − S_c, 0) / T_c`,

where `(T_c, S_c)` is `ATMOSPHERE`'s aerial lookup at the texel's screen position and its gathered distance. It
stores the result in the scene target's pre-exposed range, and the surface pass divides the scale out as it
reads. What a ray then reads is radiance leaving the body toward the camera, unexposed and with no air on it. No
new product is asked of `ATMOSPHERE`. The rays use it so:

- *Refracted:* `L_behind = L_body · exp(−K z)`, with `z` the hit's depth below the surface and `K` the
  water type's rate for light from above, as [under water](#under-water). The forward pass lit
  the body as if it stood in air, and this is the water its light crossed on the way down, taken vertically. The
  view path's `T_water` and the water's in-scatter are the equation's own, applied once.
- *Reflected:* `L_reflected = L_body`. The equation's `T_air` and `S_air` carry the air from the camera to the
  surface point, once. The air between the water and the body is left out, because `ATMOSPHERE` lends transport
  from the camera only; that segment is no longer than the reach, over which its air passes more than 99.7% at
  every wavelength (part E).

The declared approximations, and where they hold:

- Radiance toward the camera stands in for radiance toward the water. It is exact for a matte surface and
  misplaces a highlight.
- The light's path down to a submerged body is taken vertically. The refracted Sun is never more than 48.8° from
  vertical, so the true path is at most 1.5 times as long.
- A body further than 4 km from the camera is not gathered and takes the environment. It is under a pixel tall
  there, and inside that range `T_c` stays far from zero.
- On a submerged receiver identified by the Sun path, use the same volume sample for the opaque
  store and the inverse above. The air-side resolve can refine a thin moving shadow by marching
  the exact view ray. Applying that refinement only to the store leaves the difference between
  the two scatter estimates divided by transmission in the refracted view. Keep the refinement
  for exposed surfaces. Keep the direct shadow at the Sun exit for the immersed receiver.
  A partially covered texel, a displaced refraction hit or an opaque surface without a submergence
  signal can still have a different path. The half-float ceiling still applies.

**What stays tested.** The equation above is the mechanism and a diagnostic. Two properties of what one pass
hands another are contracts (C08), and a fault in either hides at the settings a scene usually runs at: a
second exposure multiplication is invisible at a scale of one, and haze left in the copy passes any test of
where the gather reads. So where each path first ships a test holds, without the equation:

- *the exposure scale once:* with only the scale changed, a water pixel's stored colour over the scale does
  not change;
- *each medium once:* what a gathered surface supplies to a water pixel is dimmed by the camera's air one
  time, seen from above (WP8), and by the water between the lens and that surface one time, seen from under
  water (WP15). The mirror view's two stretches of air are WP14's.

### Mirror views: scenery the camera cannot see

What is on screen cannot supply a reflection whose source is above the frame, past its edge or hidden behind
a nearer hill, and on still water that is most of what a viewer sees. So for water that can show scenery the
scene is drawn a second time, from the camera's mirror image in the water's plane.

- **Who draws it.** [`SCENE-VIEWS`](../ARCHITECTURE.md#scene-views), a module of its own, because a second
  view of the scene belongs to the scene's drawing and not to an effect: it needs the view's culling, lights,
  shadows and air. Water asks for a view and reads the result.
- **What water asks for.** A plane, which is a body's level with its stage; the mirrored camera; an extent,
  half the render extent each way in the first profile; and a field of view widened by the profile's margin,
  so a ray a wave has tilted still lands inside. The view holds the scene's opaque geometry above the plane,
  lit as the main view lights it, in the scene target's own encoding for that view,
  `(T_v · L_body + S_v) · E` with `(T_v, S_v)` the air between the plane and the body, with its depth and its
  coverage. It holds no sky, no water and no after-opaque effect. The sky and its clouds reach a reflection
  through the environment product, as they did.
- **Which water has one.** A plane serves every body whose level lies within the profile's plane tolerance of
  it, 1 m in the first profile, because the lookup corrects for the surface's own height: a lake and the
  channel that leaves it share one. The profile gives the count of mirror views in a frame, two in the
  first. Each frame the levels in view are ranked by the screen area of their water, and a level keeps its
  view until another's area passes it by a quarter. Water whose level has no view uses the screen-space rays.
- **The lookup.** Seen from the mirrored camera, every point of a ray reflected off flat water lies on one
  line of sight. So the reflection at a point on the plane is one read of the mirror image where that point
  projects, exactly. A surface point the waves have lifted and tilted is corrected by a fixed-point step:
  take its reflected ray as far as the mirror's depth says the last sample lay, project that point into the
  mirror and read again. Two corrections are made. Zero depth means the ray first sees sky, which still
  carries any reflected mist. Project the tilted direction with homogeneous weight zero. Use the same
  projection and unit path multiplier for the angular footprint. The next correction can still meet a
  body. Retaining the flat texel on a miss pins a straight strip of bright air to the hull's undistorted
  silhouette. A ray that leaves the image or meets no coverage takes the environment product.
- **Units.** The reflected path has two stretches, and each has one owner. The view's air starts at the
  plane ([`SCENE-VIEWS`](../SCENE-VIEWS/DESIGN.md#what-a-view-owns-and-what-it-shares)), so the image holds
  the body's radiance with the air between the water and the body on it, which the screen-space rays leave
  out, and none of the air between the camera and the water. The surface pass takes it as it stands:
  `L_reflected = colour / E`. The optics equation's `T_air` and `S_air` then carry the air from the camera to
  the surface point, once, as for every other term. Nothing is subtracted or divided, so fog between the
  camera and the water reaches a reflection through the lent operation.
- **Mist beyond the plane.** Start with the secondary view's clear air.
  Where [CLOUDS](../CLOUDS/DESIGN.md#light-returning-from-water) supplies
  a reflected kernel for this plane, integrate droplets on the segment from
  the plane to the reflected hit. With sky behind it, mist still returns
  light. Stop after 128 m, fade distant starting points over the last 16 m
  of that reach and fade at the camera volume's edge. The mirror filter
  projects each segment into the existing camera volume. If `q` points
  from the eye to the plane hit and `v` continues toward the reflected
  scene, the distance to the real eye at travel `t` satisfies
  `r² = (t + dot(q,v))² + |q|² - dot(q,v)²`. Split at each cell radius,
  including the inward leg of a steep reflection. Sample the shared
  extinction and ambient source at the projected midpoint. For an
  occupied segment also sample the [view volume](../ATMOSPHERE/DESIGN.md)'s
  reflected solar kernel after scene visibility, one additional bilinear
  read. This uses the existing 40 near intervals, with two subintervals
  per kernel in the double-depth probe. Multiply by Sun irradiance once.
  A caster above the reflected leg can shade it without touching either
  the water hit or the air between hit and eye. The off-camera roof in
  `mirror_units_gpu` changes sides to check this at both depth counts.
  Accumulate source and transmittance in order. With reflected segment
  pair `S,T`, replace premultiplied colour and coverage by
  `(E S + T c, 1 - T + T a)` before filtering. Keep depth. Fresnel still
  applies once. Direct glint still reads the Sun path at the water.
  A second level, missing coverage in the main view and the screen-space
  ray path remain limits.

  This short segment puts droplets in front of the clear air already in
  the mirror. C08's exact joint solution would include the clear transport
  up to each scattering point. With clear extinction at most `k` along
  the segment, the resulting error per unit maximum contrast of clear and
  droplet sources is bounded by `k ∫ t T_m(t) σ_m(t) dt`, since
  `1 - exp(-k t) ≤ k t`. Here `T_m` and `σ_m` refer to droplets alone.
  At `k = 0.0000375 / m` this is at most 0.0048 before Fresnel and
  camera transmission. At 0.0002531 / m the bound rises to 0.0324.
  This allowance covers ordering, with neither phase nor spatial sampling
  errors included.
- **Roughness.** The view lends one level. The water filters it into mips of premultiplied radiance and
  coverage in a resource of its own, and a pixel reads the level
  its slope covariance and its ray's length cover, as it reads the environment product. A reflection
  therefore softens and stretches as the wind rises, and at its edge it blends onto the sky's. Past the
  coarsest level the scenery's share fades into the environment.
- **With the other readers.** A registered body appears in the mirror image. Where the mirror fully
  supplies the reflection, the water can skip the local reflection traces. Across the graded channel,
  the local body, scene and sky paths supply the share left by the mirror blend. Transmission keeps
  its own rays.
- **The request.** [`SCENE-VIEWS`](../SCENE-VIEWS/DESIGN.md#slots-and-requests) takes a camera: the water
  gives it a rigid camera at the mirror image of the main one and the plane as its clip plane, asks for the
  view's air to start at the plane, and reads the image by projecting points through the view's own matrix, jitter
  included, so nothing is flipped. The view holds the plane at least 5 cm from its camera, so a lens at the
  waterline still has a mirror.

In a vertical section of a lake 60 m across under a bank, a tree and a hill, from cameras 2 m and 10 m up,
the lookup on flat water returns the scenery point the true ray meets. Under ripples of 2 cm and waves of
0.1 m and 0.3 m, the plain lookup with no correction is off by a median of 11% to 13% of the ray's length and
takes sky for scenery or scenery for sky on 8% to 23% of rays. With two corrections the median is 0.02% to
0.09%, the 95th percentile at most 8.4%, and at most 1.3% of rays are confused, all of them at the skyline
or the tree's top (part P).

Those figures show the correction can work, and diagnose a reflection that looks detached. They gate
nothing: a count of confused rays can tie while a post visibly leaves its foot. What is tested is the
flat-water lookup, a projection that must equal itself, on the Mac and in Chrome. Rough water is judged by
eye in WP14, on a tree and a far shore that must stay joined to their feet as the wind rises.

Declared approximations: radiance toward the mirrored camera stands in for radiance toward the water, which
is exact for a matte surface. A level further than the plane tolerance from every plane has no view. A
surface point off the plane sees scenery from a viewpoint that is off by twice its height, so the hidden side
of a near object can be wrong by that parallax, and the image's air starts at the plane and not at the lifted
point, which moves a term of about a ten-thousandth of the body's radiance by a few per cent. Whatever the view leaves out, other water among it, is not
reflected.

#### River Bend mirrors (WP49)

At 7f67d5af3 the mirror selector deliberately omits Charts both from candidate levels and
cache membership. A lone sloping Chart therefore returns two empty slots even at 192 m.
Registration adds flow samples only. Keep the grade. A constant body datum can be far from
the wet surface, while a tilted camera would break the secondary-view contract.

Use the existing receiver grid and prepared chart tile bounds. Intersect view rays with the
supported graded sheet, counting only the first visible wet receiver after joins. Group those
hits by stable horizontal level bands within the existing tolerance, sharing nearby planes
with other bodies. At grade 0.0025 the rise over 192 m downstream is 0.48 m. One nearby
plane can cover that difference with depth correction. Longer reaches compete by projected
coverage with the existing hysteresis. Refresh membership on support, gauge, stage and eye-side
changes. Reuse tile bounds and scratch lists, avoiding a bed scan per frame. Charge bounded
tile traversal per grid ray and at most WP36's resolved zero, one or two secondary draws,
with their existing extents and mip chains. No new view type, GPU readback or query change.

Project from the actual surface height and correct against mirror depth. Keep WP34's coverage
feather at joins and blend valid nearby samples through plane transitions. Preserve the broad
dark bank by filtering covered radiance and coverage together as fine slopes spread the image.
Use local scene and sky for the missing share. Check roughness rejection in both scheduling and
shading if wind drops the bank. Keep the direct Sun glint and air accounting intact. With no
mirror budget or outside coverage retain the resolved fallback. No ray capability is required.

Replay the owner's Opening from `/Users/ryannel/Workspace/asset-library/tmp/grove/exhibit/river-bend-81b44f7f60206501e5cc`.
Use ripples-1.json and ripples-2.json (0.72 and 1.65 m/s) with the same bed, registered flow,
walking eye, 58° lens, 1280×720, exposure and low Sun. The supplied controls disable scene mirrors.
Enable them explicitly at 192 m on High and record resolved settings. Keep the matched off arm.
Use the current checkout through public APIs on Mac and hardware Chrome. The frozen probe is
historical evidence only. Keep external assets local and replay instructions in evidence.
Pitch across the horizon and back while water stays visible. Mark a bank and tree group and
the interval their source exits the main view while their reflected location stays in frame.
Record slot heights, coverage, frame, selection and mirror costs alongside the controls.
Use the [shared motion review](../RIVERS/DESIGN.md#river-bend-in-motion-wp17) for both winds and
the joined mouth. Check that the same reflected bank stays recognizable as wind rises from
0.72 to 1.65 m/s, including the off-screen interval. RIVERS WP17 adds the fixed take.

#### The graded channel mouth (WP34)

At the 2 m uphill camera the dark band crosses water where a covered planar sample first darkens the
local reflection. The RGB witness separates this region from uncovered sky fallback. On the bank,
the merged film already follows the opaque bed normal and feathers its depth tolerance.
[Matched controls, failed trials and coverage witness](../../../.orchestrate/evidence/WATERS/WP11/mouth-depth-uphill/README.md)

Try one render-only change to how the two reflected radiances mix on the graded sheet. Use the
existing planar projection and filtered coverage to feather the covered contribution over its local
footprint, keeping local optics available through the transition. Full coverage over the bank must
still carry its reflected light. Limit the trial to the grade and reuse the existing samples and pass.
Moving the ray origin left the band in place. A global wave-height fade erased the warm bank on
rough water. Planar-off is the isolation control. The map, joined surface, film, published body-point
answers, depth and motion retain their existing authorities. WP34.2 checks the body-point answers,
join depths and shore film on shared Metal with nextest’s `main-tier` profile so the cases have
time to finish under load.

Use the same 2 m camera and matched submissions as the controls. At 12 s these are tick 719 and jitter
phase 11. Judge the full stills and elapsed pan before the witness, including the 40 m hill and
WP14.4’s Trade island views. A failed whole look or regression ends the trial. Keep the comparison
for replanning and leave WP11.8 open. An accepted treatment lands before the WP11 assembly inspection.

### Under water

The view from under water is a capability. Each frame the CPU bounds the current lens to schedule
underwater shading. Lens history also depends on the last accepted submission.

- **The lens, pixel by pixel.** A pixel is under water when its own point on the near plane lies below the
  water's surface in that column, and the surface in a column is the one drawn there. A lens half under is
  therefore split along the line where the surface meets it, wave by wave, and a camera in the hollow of a
  swell is dry. Along that line a **meniscus** a few pixels wide is drawn, in which the two compositions
  meet and the surface, seen edge on, takes its grazing reflection.
- **The lens cut.** The surface over a column of the lens is found forward, as
  [the query's cut](#bodies-and-the-query) finds the long waves' and as the sheet is drawn. The rest places
  round the lens, on the lattice of the surface's own vertices there, are each displaced by the sum of
  everything a vertex takes at that rest place: the long waves through the shore transform and the section,
  the cascades that mesh resolves, at the row's gains and short-wave weight and read where a current
  carries them, each with its horizontal displacement, and the interaction waves. The sum is made at the
  rest place, before anything is cut. The displaced triangles are then cut in world columns, and a column's
  surface is the highest triangle over it. The near plane spans a cell or two of that lattice, so a few
  nodes serve every pixel. `thrum-water-model` makes the same cut of the same sum in f64, and is the lens's
  reference. Two rules bind the builder, and where each part is evaluated is otherwise theirs: no layer is
  added at the world column to a cut of the others, and a layer whose displayed field the GPU owns, the
  cascades on a current and the wake, is read from that field in the frame, so the line is the shown
  surface's there too. On a current that means one carried displacement: the lens cut takes each cascade
  at a rest place through [the carried place](#carriage-by-the-current) the draw takes it through, worked
  out from the same row, clock and carriage values of the submitted frame. A lens cut that read the
  cascades where they would lie on still water would put its line a ripple's phase from the drawn one,
  farther each second the current runs. The model does not carry cascades, so on a current this is held
  by tracing both readers to that one displacement (WP15.1), and not by a comparison with the model.

  The form this replaces cut the long waves alone and added the short waves at the world column, as the
  query does. In a trade wind at sea the long waves' rest place lies 1.6 to 2.6 m from the column, the two
  surfaces stand about 33 mm apart, and with the lens half under that is a wedge 182 to 184 rows tall at
  1440p in which neither the drawn sheet nor the composition covers the bed
  ([WP15's reading](../../../.orchestrate/evidence/WATERS/WP15/residual-line/README.md#whole-crossings-and-the-trade-sea-gap)).
  A millimetre of surface is several rows at the near plane, so the lens agrees with the drawn sheet by
  being cut from it, never by a second function tuned to match.

  On a sampled river the whole lens can fit inside a single triangle. As the eye crosses the surface,
  both readers concentrate the same lattice around the rest place that will reach the centre of the
  near plane. They estimate it from the swell and the carried waves, then displace the new nodes as
  usual. Admission, tile bounds and chart compaction allow for the shift of up to four cells.
  At these nodes a single interaction cell can span the view. For the sheet and cut alike, average
  the displayed bilinear wake over two focused spacings either side of the node, at most half a
  wake cell each way. Where a grid line crosses that footprint the average rounds off the sudden
  change of slope. Planar stretches keep their exact height. The correction fades out between
  1.35 and 2.5 near-plane distances from the eye. The simulation and point queries are unchanged.
  The meniscus shares one grazing reflection across the wet and dry edges.
- **Admission.** The current lens cut and underwater composition run unless the CPU can place the whole
  lens above a height that no surface shown over its footprint can pass.

  The bound is taken where the sheet is summed, at rest places, and not in the world columns under the
  lens. A vertex shown over the footprint stands at what every layer gives at its own rest place, and that
  place need not lie under the lens: in a trade wind the long waves alone carry a vertex 1.6 to 2.6 m
  sideways, so a short-wave crest read 2 m away can stand over a lens whose own columns hold a trough.
  The rest places that can reach the lens are those of every vertex of a triangle that can stand over the
  footprint: the footprint grown by the sum of every layer's largest horizontal displacement, the long
  waves' included, and by one cell of the surface's lattice there. Every term below is taken over those
  rest places: a layer's highest value, a gain, a short-wave weight, and whether a wake window overlaps.

  The bound is the sum, layer by layer, of a height the layer cannot pass at any of those rest places.
  - *The long waves*: the highest they stand there, through the shore transform and the section.
  - *Each cascade*: a ceiling, a height its field passes nowhere in the frame, at the largest gain and
    short-wave weight among those rest places. A ceiling holds wherever a current carries the cascade. On
    still water with no current, where the CPU holds the cascade's field, it may take the cascade's
    highest value over those rest places in place of the ceiling.
  - *The wake has no term, because nothing bounds it.* Its height is the GPU's state, a game may post
    impulses of any finite strength, and they add where they overlap. So where a wake window that is not
    at rest overlaps those rest places, the lens is admitted, at whatever height it stands. A window is
    at rest while it has taken no body's pressure and no impulse since its last reset, which the CPU
    knows from what it posted.
  - *Rain rings, a river's flow bands and a chart's still surface* each have a term from WP43, given in
    [a dry camera in rain and over a river](#a-dry-camera-in-rain-and-over-a-river-wp43). Until then each
    admits the lens outright.

  Wherever the CPU cannot bound a layer, a horizontal displacement or the rest places themselves cheaply,
  it admits the lens. The bound errs one way. It may admit a lens that is dry, which costs the gather and a
  composition that keeps no pixel, and it never refuses a lens with a pixel under the shown surface, which
  would be a dry hole in the picture. Exact admission is not sought under a wake or on a current: those
  displayed fields are the GPU's, and reading them back would put a wait in the frame. Whether a pixel is
  under water is never the bound's to say: the lens cut decides it.
- **The surface from beneath.** The surface is drawn two-sided. Its underside is shaded by Fresnel's law
  from the water's side, with a refractive index of 1.333. Within 48.6° of the surface's normal a ray leaves
  the water, which is Snell's window. The refracted ray is traced in air on screen as
  [a reflected ray is above water](#optics): against each registered body it can meet, across that body's
  box, and against the copied scene over the reach. It reads the gather where it meets copied geometry that
  stands above the water, and otherwise the environment product in the refracted direction, with the air
  beyond the surface applied once. A hull beside the lens is met a few centimetres along the ray, just above
  its own waterline, so a body is found along its whole box from the surface point on and never by a march
  whose steps are sized for the reach: its image in the window is whole up to the waterline, where it meets
  the hull seen directly through the water. Outside the window all of the light is reflected. The reflected ray is traced on
  screen as it is above water, against registered bodies and the copied scene. Where it leaves the
  view it can take the [unseen bed's light](../RIVERS/DESIGN.md#the-unseen-bed-under-a-shallow-reflection-wp14)
  from the submerged part of that same copy. Without either source it takes the water's own light
  along the reflected path down to the map's bed. The slope covariance softens
  the window's edge. Foam dims what the window lets through and scatters the water's light back, so from
  below it reads as a pale ceiling.
- **The water between.** For every pixel under water the view path runs through water from the lens to the
  first of the underside and the copied opaque depth, a length `s`. The pixel is `T_w(s) · L_end + S_w`, with
  `T_w = exp(−c s)` in each channel from the water type. `L_end` is the underside's radiance, or a body's or
  the bed's from the gather as `L_body · exp(−K z)`, with `z` its depth below the surface, which is the rule
  the see-through ray already uses. `S_w` is the light the water scatters into the path. The water is lit
  from above, by the Sun through the surface and the cloud factor once and by the sky, and that light falls
  off as `exp(−K z)`. Along a path from depth `z₀` that climbs at sine `m` it integrates to
  `J₀ exp(−K z₀) (1 − exp(−(c − K m) s)) / (c − K m)`, which part Q holds to a numerical integral. `c`, the
  backscatter and `K` are the water type's. The exposure scale multiplies once.
- **How it is drawn.** In the water's own pass. A draw over the pixels under water writes the composition
  for those that see no surface, from the gather, and the two-sided surface then draws over it wherever it
  is nearer. The gather copies the screen while the lens is admitted. Nothing is laid over the frame
  afterwards, so no pixel takes the water twice, which [WP15 tests](#optics) on a panel seen through two
  lengths of water.
- **The frame contract.** The underside writes depth, motion and reactive coverage as the upper side does,
  so a cloud march still stops at the water. WATERS retains the per-pixel lens coverage from the last
  accepted history sample for this view. A lens the CPU proves wholly dry has implicit zero coverage.
  Otherwise the lens cut supplies coverage even where the water sheet is occluded. Advance coverage with
  the [submitted water sample](#the-surface-and-the-frame-contract), including when the new sample is dry.

  On Metal and Chrome, when either sample admits the lens and history is valid, WATERS draws a
  fullscreen triangle over the opaque scene before the sheet, independently of the underwater colour
  draw. It samples scene depth to locate the visible point and projects its corresponding point into
  the accepted lens raster, accounting for both rasters' jitter and extents. Use the same world point
  for stationary geometry and the view direction for sky. For a point on the rigid hull, carry its
  hull-local position between the two poses the opaque draw supplies with its registered bounds.
  Compare the medium there with the medium at the current pixel. Where it switched in either direction,
  max-blend 1 into the frame's reactive attachment. Elsewhere discard. Colour and motion writes are
  masked off and depth writes are disabled. Thus the first wholly dry submission can reject the old
  underwater hull colour with the underwater composition skipped. When the CPU proves both lenses dry,
  WATERS skips the comparison draw.

  Where the sheet subsequently wins depth, its fragment makes the comparison at the sheet's own
  reprojected material point and includes it in the surface's reactive output. The meniscus keeps its
  reactive coverage. Reconstruction reads the resulting attachment with the visible surface's colour,
  depth and motion.

Declared approximations: in a profile without [caustics](#light-under-water-caustics-shafts-and-the-meter)
the bed is lit evenly through the surface, and without shafts the water's light is even. The exposure scale
is the camera's, and follows the light down only where the game gives its camera the water's factor.
Sunlight's path down to a body in the gather is taken vertically. Under a crest that overhangs, the highest surface decides, so inside the hollow of a pitching
wave the lens reads as under water. Anything transparent that a scene draws after the water takes none of
the water's murk.

**The window shows what the camera's own view holds.** The refracted ray is traced on screen, so scenery
above the water that lies outside the frame shows as sky, as it does in a reflection on water with no mirror
view. Looking straight up, that is everything near the horizon. From the example's lake camera the island's
bank stands 47 m off and 12 m above the lens, 76° from the view's axis, and a 105° view reaches 69° at its
corners. In the true window that bank would be a strip under 2° wide against the rim. So a far shore is not
drawn in the disc, and a hull beside the lens is. No colour is made up for scenery the copy lacks, and no
view is widened to bring it into the gather. A second view for the window is not built: cue W9 asks for
the sky through the window, and a game that needs the shore in it is a planner's to add, on `SCENE-VIEWS`.

Declared cost: a camera over a live wake window is admitted while it is dry, so a camera that follows a
craft pays the whole-screen gather and a composition that keeps no pixel in every frame. The gather
measured about 0.2 ms at 1440p on the M3 Max
([WP15's record](../../../.orchestrate/evidence/WATERS/WP15/dive-cost-32a3d8367e00.json)), and WP15.9
records the view. No profile value stands in for a bound on the wake: a ceiling the solver does not keep
leaves a dry hole under any wake taller than it. Holding the shown wake under a ceiling in the draw, the
lens cut and the query would make one true, and is not built; if the record shows the dry lens costs
enough to matter, a planner adds it.

The views an item calls straight up are taken 0.01° off the vertical. The example's camera takes +Y for up
and refuses a look along it, and 0.01° moves the centre of a 105° view 0.096 px at 1440p. No up vector is
added to the camera for this. Every view WP15 inspects from under water is taken at the dive camera's 105°
field of view, at every pitch and on both lake stages.

### Light under water: caustics, shafts and the meter

Sunlight under water is not even. The waves focus it into a moving net on whatever lies below, the net
stands in the water as shafts, and all of it dims with depth, which the camera has to follow. One field
carries the first two and one number the third.

- **The beam and the rest.** Sunlight below the surface falls off as `exp(−K z)`. The share of it that has
  not yet been scattered, `D(z) = exp(−(c − K) z / μ)`, with `μ` the cosine of the refracted Sun from the
  vertical, is still a beam: waves focus it and a hull shadows it. The rest has been scattered and is even.
  So nets and shafts fade with depth by the water type alone. With `c` = 0.25 and `K` = 0.08 a metre and the Sun 30° from
  the zenith, the beam is 0.83 of the Sun's light at 1 m, 0.40 at 5 m and 0.03 at 20 m.
- **The caustic field `C`.** The beam's irradiance at a place and a depth, as a ratio to its irradiance
  under flat water. It is made each frame in `simulate`, by carrying the surface's light down. Over a
  **window** of the water's plane, each cell of a grid is moved along the Sun's rays as the surface refracts
  them there, by the slope of the function the surface is drawn from (the wave field at the body's gains
  and the interaction waves), to a level plane at one depth. It is drawn there with additive blending, and
  each cell spreads its own light over the area it lands on. Light gathered brightens, light spread out
  dims, sheets that cross add, and the total is the light that entered. One draw is one **rung**; rungs are
  a factor of √2 apart from 0.25 m to 16 m, thirteen in the first profile. Each is then blurred by its depth
  times the slope of the waves the cells do not resolve, which the wave field keeps as a variance, and by
  the Sun's disc. A rung is addressed along the Sun's mean refracted ray, so a beam keeps its place from
  rung to rung.
- **Reading it.** At a depth between two rungs the field is their mix in the logarithm of depth. Shallower
  than the first rung its departure from 1 scales with depth, so it is exactly 1 at the surface. Deeper
  than the last it is the last. Outside the window it is 1, reached across a border. The window follows the
  unjittered view, snapped to its cells so the net never swims. Centre it where the view meets the
  water. As the view approaches the horizon from either side, ease the centre forward so a small
  tilt cannot switch off the light on the bed. Limit the advance to three eighths of the width less
  one snap step. This keeps the wave height under the eye clear of the fading border.
  The first profile has one window 18 m across with the finest cascade's cell, 3.5 cm. With the
  field goes one texture of the water's level and its beam rate `(c − K)/μ` in each column of the window,
  from the map.
- **On what lies under water.** The water registers a **Sun-path factor**, `1 + D(z) · (C − 1)`, for a
  receiver `z` below the water's level in its column. The forward pass multiplies the receiver's direct
  Sun by it, beside the cloud factor ([a ruling](#what-waters-asks-of-other-modules)). So the net is on the
  bed, a hull and a sunk float as the Sun's own light is: none inside a shadow, none on a face turned from
  the Sun, and none above the water's level, where the factor is exactly 1. The map owns the still level and the footprint of each body. In daylight the same
  texture holds a near surface displacement in its green channel. In that channel
  texels span the moving caustic window at the finest active spacing. The other
  channels keep their world mapping. This works over an unbounded sea, where the
  still level is uniform, and cannot grant ownership to a dry column.

  Sample the surface field at the world column. Undo horizontal drift before
  reading the pressure wave. If the drift spans more than a cell, evaluate the
  field again at the shifted location. One correction from the displacement
  Jacobian and the tangent gives the height, falling back to a fixed-point step
  near a fold. The forward receiver and each shaft sample use the same bilinear
  rise. Weight it down to zero across the window border. Sample the Sun exit
  again along the mean refracted ray. Where the surface falls, interpolate
  the two depths to place the crossing between the receiver and its first
  projected exit. The ladder remains on the mean plane because each focusing
  ray already carries the wave's displacement. Where a crest covers a point
  above that plane there is immersion and shadow but no focused rung.

  This is a local single-valued approximation. It does not follow the underside
  of an overturning breaker. Distant columns and the sleeping night field keep
  the map level. A quality change, sunrise or history reset republishes the
  window. The [day and night probe](../../../examples/water/tests/caustic_night_gpu/receiver.rs)
  crosses the same waterline twice on a moving swell and checks the distant
  column, the nighttime tide and the return to darkness.

  The net reaches the gather inside the
  receiver's colour, so it shows from above through clear shallows as it does from below, and no water pass
  applies it a second time. The depth's own dimming, `exp(−K z)`, stays where the gather applies it.
- **The Sun's path bends once.** Under water the Sun's rays run along its refracted direction, for every
  reader. The field is addressed along it. A receiver under water reads its Sun visibility at the point
  where its refracted ray leaves the water, which the same ruling gives the forward pass. The shafts read
  theirs there too. So a hull's shadow on the bed, the dark water under the hull and the lean of the beams
  agree, and none of them leans past 48.6°. Both readers take that point from one function. A receiver that
  sampled the shadow along the Sun's direction above the water while the shafts sampled it at the exit point
  would each draw a dark patch, in two places. WP16 tests that the bed's shadow and the dark water over it
  meet, on the Mac and in Chrome. The dark water is known there by what the blocker does to it: just above
  the shadowed bed the shaft pass leaves the water darker than it is with the blocker taken away, since
  the marched part, below, is negative under a blocker and not zero. Where Snell's law puts the two
  patches is a diagnostic.

  A fully submerged stone can block the beam before it reaches that exit. The main view therefore
  also sees nearby casters along the mean refracted direction. The receiver and the shafts compare
  four neighbouring depths against the segment from the sample to the exit. At a solid surface each
  comparison starts on the receiver plane. Both take the lower visibility of the two parts of the
  path, so a hull crossing the surface casts one shadow.

  The [near view](../../../crates/thrum-render/src/synthetic/shadow/refracted.rs) occupies the free
  quadrant to the right of the terrain height map. It adds a caster draw per admitted batch inside
  the existing pass when the scene requests refraction and Sun cascades. It uses a 1024 × 1024
  viewport and fades between 9 and 12 m from the eye. Both ends of the depth interval clip triangles.
  Clamping individual vertices there bends long stretches of the bed into their own shadow.
  [The low-Sun test](../../../examples/water/tests/under_sun_path_gpu.rs) moves a camera over a wide
  bed and checks the shadows of panels above and below the water.
- **Shafts.** The water between the lens and what it sees ([under water](#under-water)) scatters `J₀`
  evenly. Of that, the part `J_s` that the Sun's light under the surface supplies is, while it is still a
  beam, scattered by the water type's phase function `p` of the angle `γ` between the view path and the
  refracted Sun, normalised so that even scattering is 1, and it carries the field and the Sun's
  visibility `V`. The source on a path is `exp(−K z) · (J₀ + J_s · D(z) · (p(γ) · C · V − 1))`. Its even
  part is the closed form the view from under water already has. With `κ = (c − K)/μ`, the part that
  depends on direction alone is a second closed form,
  `J_s (p(γ) − 1) exp(−(K + κ) z₀) (1 − exp(−(c − (K + κ) m) s)) / (c − (K + κ) m)`, which brightens the
  water round the Sun's direction. What is left, `J_s p(γ) D (C V − 1)`, is zero in a calm with nothing
  overhead and is **marched**: a bounded count of steps along the path, each read at the level of the
  field's mips that covers the stretch of the map the step crosses, so a path across the beams reads their
  mean and only a path along them resolves them. The march runs at a reduced resolution with a jittered
  offset, is joined to the full picture by depth, and writes no history of its own. `V` is the scene's Sun
  visibility, lent as one tap ([a ruling](#what-waters-asks-of-other-modules)), at the point where the
  sample's refracted ray leaves the water.
- **The marched part is signed.** The two closed forms hold the beam as if nothing blocked it. Where `V` is
  1 and the field is 1 the march adds nothing. Under a blocker `V` is 0 and the march is `−J_s p(γ) D`: it
  takes the blocked beam back out, so the water under a hull is darker than the open water beside it, by
  what the beam would have scattered there, and is not merely water without shafts. A march that wrote
  zero under a hull would leave that water as bright as open water. So what the march stores, its
  reduced-resolution target and its join to the full picture all keep the sign, and nothing clamps it at
  zero before the three parts are summed. The sum cannot go negative: `J_s` is a share of `J₀` and `D` is
  at most 1, so the source is never below `J₀ − J_s D`. With the example coefficients above, a bed 6 m
  down and the Sun 20° up (`μ` = 0.71), `D` is 0.24: beside a floating box's shadow the marched part of a
  sample at the bed is 0, and inside it −0.24 of `J_s p(γ)`.
- **The meter.** V4's exposure is a level incident meter at the camera. Under water the light at the lens
  is the light above times `f = t · exp(−K z)` in each channel, with `z` the lens's depth below the surface
  the model evaluates at the display's time and `t` the surface's transmission of light from above, mixed
  toward 1 by the share of the lens that is above water. `thrum-water-model` gives `f` for a camera, the
  game raises it to its camera's **adaptation share** and puts it in its camera request as the meter's
  medium factor ([a ruling](#what-waters-asks-of-other-modules)), and the meter multiplies the incident
  light it reads by it. A share of 1 holds mid-grey whatever the depth, 0 is the sky's meter, and between
  them deeper water is darker by the rest. The example starts at 0.75, a value to be tuned, which leaves a clear sea
  0.6 of a stop darker at 20 m and a murky lake 0.6 darker at 3 m (part T's water types). The meter's own low-light key and
  its limits apply as they do at dusk.

In a vertical section under a rippled surface, with the Sun 30° from the zenith and winds of 1, 4 and
8 m/s, the map's mean stays within 2.3% of 1 at every depth to 16 m. Its contrast is within 20% of a
reference that carries every wave down to 2 cm on a grid sixteen times finer, from 1 m down; shallower it
is between half and nine tenths of the reference's, because ripples shorter than 7 cm make a net finer than
the cells. Without the blur it is 60% to 85% over from 4 m down. Read midway between rungs √2 apart the field keeps
94% of the contrast of a map made at that depth and correlates 0.98 with it; a factor of 2 apart, 85% and
0.95. Looking up along the refracted Sun from 3 m down, the beam's scattered light varies by 14% from ray
to ray across a 6° fan, by 8% at 5° off it, 1.2% at 10° and not at all level, so shafts stand round the
Sun's direction and nowhere else. A march of 16 steps is within 1.4% of a fine integral along the beams,
and within 3% off them and across them once each step reads the mean of what it crosses, where point
samples across them are 10% off (parts R and S).

Beams need depth. A look up along the refracted Sun gathers the beam's scattered light over the water
between the lens and the surface, and the waves gather the light into sheets only some way down. With the
Sun 60° up, from 1 m down that path is 1.1 m long and hides a quarter of the surface behind it, and the
light scattered on it varies from ray to ray by 1.4% to 3.5% in winds of 1 to 8 m/s, where from 3 m it
varies by 14% to 18% on a path that hides over half. As a share of the picture the streaks are under 1%
from 1 m, about 10% from 3 m and about 20% from 10 m. A murky lake hides more on the same path and still
shows under 3% from 1 m, and 13% to 19% from 3 m.
With the Sun 15° up the light crosses the surface at a slant, the waves focus it
sooner, and the same share from 1 m is 5% to 8% in the sea and 12% to 20% in the lake (part S3). Those
figures are for part S3's water, which is more opaque than the water the example's dive draws, and in the
example's water two of the stations they promised did not read as separate beams:
[beams in shallow water](#beams-in-shallow-water-wp26) records the WP26 study and the handoff to WP27. So from
1 m under a high Sun the water round the Sun's direction is a glow, which is the direction's closed form
with a little of the march in it, and it changes as the waves pass. That is what a swimmer just under the
surface at noon sees too: the Sun broken up on the surface overhead with a glow round it, and the beams
standing in the deeper water. WP16's builder found the same in the frame: three looks from 1 m at noon in
a breeze each gave the glow, while beams stood from 3 m and 10 m and from 1 m under the lake with the Sun
low. Nothing is added to draw beams from 1 m under a high Sun, where the water has none.

The field's own contrast does not fall with depth. It climbs to the depth where the waves focus and stays
high below it: at 4 m/s the map's is 0.31 at 0.5 m and 0.40 at 8 m (part R2). What softens with depth is the
net on a receiver, `D(z) · (C − 1)`, whose contrast there goes from 0.28 to 0.09, together with the blur. So
nothing asks the field to fade with depth, which would dim the net a second time. The field is tested for
what it must be whatever its tuning: exactly 1 under flat water, uneven under waves, changing with the
surface and from rung to rung. The softening is judged by eye on the bed in WP16.

Declared approximations: the net is no finer than the waves the wave field resolves, 7 cm, and ripples
below that only soften it. Beyond the window the field has unit gain. Outside the near view the exit
alone determines visibility. The near view holds one depth, so geometry above the exit can hide a
submerged blocker from it. The general forward material still uses the Sun's air direction for shading.
The water example's immersed receivers also bend the direction used to shade the surface.
The Moon makes no net. Seen from above the water, the water's own light stays even: the
net on the bed shows, shafts do not. From 1 m under a high Sun the shafts are a glow and not separate beams. At WP16 close, from 3 m under the lake at noon and from 1 m under the sea with a low Sun, the rays merge into a glow in the example's water; on the lake's and the sea's beds, the hull and a sunk float the Sun's light moves and does not join into a net; and beside the keel the water in the hull's shadow does not read darker than the water next to it. The meter's depth takes the wave field and not the interaction waves.

### Field overlay (WP10)

The scene selects the field through its typed controls. `thrum-water` reads the map row (body, depth and
current), the surf transform's lag, exposure and breaking index, the wave field's height and slope variance,
the interaction field and each foam stock from their ordinary producers. The query overlay draws the
mailbox's posted points at their actual positions with the per-band support returned for that post.
A pending point has no reported support. Composite the overlay over the ordinary image, outside water and
reconstruction history. Displaying a field never advances it or issues another query.

### Capabilities, recipes, limits and knobs

- **Capabilities.** A scene's water profile names the capabilities it wants. One it leaves out declares no pass
  and no resource, and the surface's shader is prepared without its reads, so it costs nothing. Changing the set
  is a profile change.

  | Capability | What it adds | Needs |
  |---|---|---|
  | Open water, always present | The map, the surface, and the optics of sky, Sun and water | |
  | Waves | `SEA`'s wave field at each body's gains | |
  | Body query | The query dispatch, its ring and mailbox | |
  | Interaction waves | The two levels and their sources | Body records or impulses |
  | Whitewater | The foam stocks, their births and transport, and the whitecap estimator beyond them | A foam pattern; hull births need body records |
  | Surf | The shore transform's lags and exposures, the bed's min-max pyramid, and the breaker section | Waves; a bed |
  | See-through water | The gather where water is thin, and the scene through it | |
  | Scene reflection | The gather and the march where water is mirror-still | |
  | Body optics | The gather and the rays for registered bodies | Body records |
  | Scene mirror | Mirror views and their lookup | `SCENE-VIEWS` |
  | Reflection by ray (WP39) | The reflected rays, their gather and its history | `RAY-TRACING`'s radiance at a hit; a device that traces rays, on the Apple recipe |
  | Thrown water (WP38, WP40) | The causes of thrown water, its particle kinds and their births | `PARTICLES` in the scene's list; body records or impulses for hulls and impacts, whitewater or surf for breaking waves |
  | Underwater view | The lens test, the underside of the surface and the water between | See-through water |
  | Caustics | The caustic field, and the Sun-path factor on what lies under water | Waves or interaction waves |
  | Shafts | The beam's scattered light in the view from under water | Underwater view; caustics |

  Open water alone is a still pond under the sky. With waves it is the sea of a sunset demo.
  Prepare a WP10 route for its full live range. A calm-to-gale route enables waves and whitewater at
  preparation so wind can raise crests and foam from calm on the same profile.
- **One physical profile on every recipe.** The map and its joins, the gains, the swash ratio and margin height, component count, cascade layout and loop, the shore transform's wavelengths, stage spacing and floor, the breaker ratio and the breaker section, the interaction levels, their depth ladders and their count of solves, and query
  semantics are the profile's, never a quality setting (C04). Chrome and the Mac float the same body on the same
  sea.
- **Smallest force wavelength (WP10.10).** The scene declares `smallest_force_wavelength_m` on
  `thrum_water::Profile` at preparation. Omission admits all three ambient wind cascades to body queries,
  preserving the existing profile. An explicit value must be finite and positive. Compare it once with
  each cascade's longest wavelength in the prepared spectral partition. A whole band strictly below the
  cutoff is visual-only. Equality or a band spanning the cutoff admits the whole band. Admission stays
  fixed as wind power and query radius vary.
  The WP10 example declares **0.30 m** on both hosts across all wind presets. The finest band's upper
  wavelength is about 0.289 m, so only that band qualifies. The two coarser bands keep their full cadence.
  This rule applies to the ambient wind cascades alone. The cutoff is fixed for the prepared profile.
- **Limits are inputs.** Transform length, workgroup memory, storage formats and counts, and sampled textures per
  stage are read from the capability record and refused at preparation when exceeded. Levels and endpoints are
  array layers so the surface pass stays inside sixteen sampled textures.
- **Recipes.** Both recipes run the portable kernels first. An Apple-tile variant (f16 working precision, a
  different transform layout) is promoted only by a paired measured win with no visible difference in the same
  views and the body query's tests still passing.
- **Knobs.** Each is a named runtime value in `EFFECT-GRAPH`'s list with a declared invalidation: surface mesh
  density; field-cache reach; the cadence of the field cache and of cascades below the profile's smallest force
  wavelength; foam cadence and level size; reflection steps, reach, slope allowance and mirror limit; the count of mirror views and their extent; the gather's resolution and the sight depth; the caustic window's size and cell, its count of rungs and its cadence; the shafts' steps and resolution. A layer evaluated less
  often than every frame is carried between evaluations by its rate of change, with its slopes held. None changes
  what a query returns.
  From WP36 a [quality preset](#quality-settings-and-presets-wp36) gives each knob its value and the steps the
  governor takes from it.
  For wind cascades, cadence one evaluates every band for display. Cadence two evaluates visual-only
  bands every other submitted view, skipping their transform and mip generation on the intervening view.
  A cadence edit refreshes their display samples at the next submitted view and invalidates their display
  history. Body queries use the same admitted bands
  at both settings, including on a frame where the display holds the finest band.

### Quality settings and presets (WP36)

The owner, 12 December 2026: "Keep the 120 Hz target, but be realistic: full effects may not reach it on this
Mac, so water gets quality settings. 30 fps is the floor, even if it may not be reachable here yet; see how far
we can get. Never delete meaningful quality because it is expensive: keep it as a setting that more powerful
machines can enable."

Until now the water had two ways to cost less: a scene left a capability out of its profile, and the governor
stepped knobs down when frames ran late. Neither lets a person say how much water a machine should draw, and
neither keeps a look that this Mac cannot afford. Shipped games answer with settings: Red Dead Redemption 2 has
separate water refraction, reflection and physics settings under one parent, and Grand Theft Auto VI ships
flatter water and softer reflections on its weakest console. Thrum takes that shape, with one difference its
contracts force: nothing a game reads may move.

- **A quality setting** is one named choice for one costly part of how water is presented, with ordered
  levels from least to most. There are seven. What each level holds is the builder's, set by measurement and by
  eye; the list of settings and what each governs are fixed here.

  | Setting | What its levels govern | Lowest level |
  |---|---|---|
  | Surface detail | Mesh density, the field cache's reach, the display cadence of cascades below the smallest force wavelength, and how far from the camera the surface still reads each fine layer | The coarsest mesh on which a float still sits on the surface that is drawn |
  | Reflections | Which providers of [the reflection slot](#optics) run and how hard: the sky alone, the screen's trace, one mirror view, two, their extent, and [a ray](#reflection-by-ray-wp39) where the device traces rays | The sky and the screen's trace |
  | See-through water | The gather's resolution and the sight depth | A coarser gather; the bed still shows through the shallows |
  | Caustics | The window, the count of rungs and the cadence | Off: no caustic pass or resource, and no Sun-path factor read |
  | Shafts | Steps and resolution | Off |
  | Foam | Level size and cadence of the foam stocks | The coarsest level; births, transport and ageing are unchanged |
  | Thrown water | The crest spray pass until WP40 retires it; from WP38 whether [thrown water](#thrown-water-spray-and-splashes-wp38) is on, and from WP40 the level of the particle budget it draws at | Off: no kind is declared and no birth is posted |

- **A quality preset** sets all seven at once. There are four.
  - **Ultra** holds every setting at its highest level: everything this design describes, at its authored
    quality, with nothing reduced for cost. Its aim on this Mac is the floor of 30 frames a second. Where it
    does not reach the floor yet the record says so, and Ultra is not thinned to reach it.
  - **High** is the water as it stood before WP36: the values the accepted looks of WP10, WP13, WP14 and WP16
    were judged at. It is what the water prepares when nothing names a preset, so every existing test, exact
    baseline and review stands.
  - **Medium** aims at the display's refresh on this Mac, on the Apple recipe at the 67% render scale. It gives
    up what a player notices least first.
  - **Low** is the least water that still reads as the same water, for a machine weaker than this one.
- **What no setting touches.** The physical profile, as listed under
  [capabilities, recipes, limits and knobs](#capabilities-recipes-limits-and-knobs): the map and its joins,
  gains, surf, the interaction levels and their solves, the bands admitted to the body query, and what a query
  returns. Waves, interaction waves, surf and the body query are never switched off by a setting. A float
  rides the same sea at Low as at Ultra, in Chrome as on the Mac (C04).
- **How a preset is resolved.** A preset, or a level for each setting, is part of what a scene asks of the
  water at preparation, beside the profile and apart from it. Preparation turns it into two things the water
  already has: the set of presentation capabilities that are declared, and each knob's value with the steps
  the governor may take from it. A level that is off declares no pass and no resource, as a capability left
  out of the profile does. A capability the scene's profile leaves out stays out at every preset. A level the
  device cannot run, as a ray on a device with no ray query, resolves to the highest level it can, and the
  resolved selection the game reads names both.
- **The governor steps down from the preset.** With the governor on, each knob starts at the preset's value and
  is lowered by tier when frames run late, and restored, as WP11.3 proved. It never raises a knob above the
  preset. The policy's order is `APPLE-PRESENTATION`'s and unchanged: render scale first.
- **Changing a preset while the water runs** re-prepares presentation along the path a capability change takes
  today, and tells reconstruction its history is reset. The tick's state is not presentation and is kept:
  interaction waves, the query's ring and mailbox, and body records. So a wake already laid is still there and no
  float moves. Foam stocks are kept where their level size is unchanged and re-sampled where it changes.
- **Where a person sets it.** A launch value and a typed control in the water example, on the Mac and in
  Chrome. The public guide says how a game passes one. A settings menu for a game, and presets for clouds or
  the atmosphere, are not this module's.
- **The rule for every later cut.** A change made for speed either leaves the look as it was at every preset,
  and then it applies to all of them, or it lowers a look, and then it is a lower level of a setting and the
  level above keeps the look. No look this design describes is removed for cost.

The default stays High on every device until a record supports another choice, and the choice of this Mac's
default from WP37's record is the owner's ([plan](PLAN.md#open-for-the-human)).

### Speed at each preset (WP37)

The targets are the owner's: the display's refresh, 8.33 ms a frame at 120 Hz, and a floor of 30 frames a
second, 33.3 ms. They are aims that records are set beside, not gates
([decision 3](../VISION.md#goal-and-exit-rule)): "see how far we can get".

**Where the time goes.** WP11.5's record of 8 December 2026, at the showcase's extent (1280×720 rendered), the
Gale chase from overhead, capture off, taken under load, medians on tick frames:

| | Apple recipe, MetalFX | Portable recipe, TAAU |
|---|---|---|
| Whole frame with water, GPU span | 21.8 ms | 36.8 ms |
| The same frame with no water | 2.3 ms | 3.0 ms |
| Water surface | 6.8 ms | 7.1 ms |
| Crest spray | 5.6 ms | 5.8 ms |
| Lens medium rejection and lens coverage, with the camera dry | 2.5 ms | 2.4 ms |
| Whitewater | 0.8 ms | 0.8 ms |
| Present and tone encode, which are not water's | 0.5 ms | 13.0 ms, against 1.2 ms with no water |

So on the Apple recipe this view is already over the floor and about 13 ms from the refresh. Five passes hold
most of the water's time. On the portable recipe two passes that are not the water's grow more than tenfold
when water is drawn. That is explained before anything on that recipe is priced: it is either time another
pass's work is charged to, or a real cost the water causes downstream, and the two call for different work.

**What is tried, and when it stops.** Each of those passes gets at most three trials, and
[the cut table](#wp10-surface-lens-and-caustic-cost-at-1440p) still lists what WP10 left untried. A trial is a
paired, capture-off timing of the same view before and after, on both Mac recipes, with the views below looked
at. Directions worth a trial, none of them required:

- *Water surface.* The repeated row and field evaluations at mesh transitions and the sixteen reflected-sky
  samples a pixel, both from the cut table. Reading the fine layers (interaction waves, foam, the finest
  cascade) only as far from the camera as their detail is larger than a pixel.
- *Crest spray.* Drawing it only where births are, and at a lower extent with a depth-aware upsample. It is a
  level of the Thrown water setting either way, and WP40 replaces the pass with particles.
- *The lens passes with the camera dry.* A live wake admits the lens at any height, because a wake's height
  had no bound when the admission was written. A bound taken from the interaction levels' own state would let a
  dry camera skip both passes. The lens crossing a wake's crest at the waterline must still be caught. Rain and
  a river admitted it the same way, and [WP43](#a-dry-camera-in-rain-and-over-a-river-wp43) bounds those first.
- *Whitewater.* Its cadence and level size are already knobs. The code review of 12 December (W2-6) asks for
  a profile before any change, and names what it expects to find: a cell with a bed inverts the long waves by
  a fixed point of up to 192 rounds to 10 µm, where foam needs centimetres; the offset could start from the
  last tick's; the column could be taken at the coarse level and interpolated; and the held measure reduces
  65,536 parcels in one workgroup.

A trial is kept when it lowers repeatable cost and the views hold. A trial that lowers a look is kept only as
a lower level of a setting ([the rule](#quality-settings-and-presets-wp36)). After three trials a pass keeps
what it has, and the record says what was tried.

**The views.** The Gale chase, the dawn lake hold with the craft crossing (WP14.6), the Trade beach from the
sand (WP13) and the dive to the Breeze bed with its shafts (WP16). They are judged at High and Ultra against
their recordings from WP36, and at Medium and Low for anything new that is wrong.

**The closing record.** For each preset on each Mac recipe, in the Gale chase, the lake hold and the dive: the
whole-frame GPU span on tick frames and on repeat frames, the water-absent frame, each water pass by name, and
the span set beside 8.33 ms and 33.3 ms, with the highest preset inside each, or that none is. It is taken
under the `gpu` lock while others build and says so. Presented cadence on the built-in panel is WP11.6's one
sitting, which follows this work package and runs at the default preset.

### Thrown water: spray and splashes (WP38, WP40)

<a id="thrown-water-spray-and-splashes-wp38"></a>

The owner, 12 December 2026: "Spray, splashes and other particles: the planner decides where they fit in the
engine, including a new module if that is best."

**Decided: a new module, [`PARTICLES`](../PARTICLES/DESIGN.md).** It draws particles for any module or game.
Water says where it throws water and how hard, and gives the look of its spray as data. The reasons:

1. [The engine requirements](../../design/ARCHITECTURE-BRIEF.md) already name the responsibility, V5 Effects:
   particles, decals, trails and impacts, which "Consumes typed causes from gameplay/environment; does not
   invent a competing source of physical truth". No module built it.
2. Water is one of several users. `RIVERS` draws its own batch of particles at a heavy fall's foot. `PUDDLES`
   left rain in the air unplanned for want of "an owner for particles" (owner decision 27). The racer will
   want dust and sparks, and animals crossing a ford want splashes.
3. What is hard about particles is the same for all of them and none of it is water: blending against the
   scene and the water surface, lighting by the one sky and Sun, a budget the governor can lower, and one rule
   for pauses, held time and captures.
4. What only water knows is where it throws water and how hard. That is a cause, and causes are already this
   design's seam: "causes are plain records with stable IDs".

**What this module owns.** Water owns the causes, the kinds and the births. The shared particle
handoff below is the intended boundary. The current bounded spray bank still draws the airborne
water in the water contribution. We have no evidence here of parity with a replacement particle pass.

**Attached water at the bow.** For a moving powered hull, the first 32 of
64 contact lanes hold 16 samples on each side of the waterplane entry. A measured waterline marks
the hull as powered on a tick when its hub clears the water, because the bow is usually still in it.
Clearing the lanes on such a tick made the whole sheet blink. Each uses the
same local velocity, including yaw, as the film sweep. Both the measured section and
the default cubic have a finite entry angle. The remaining
lanes carry detached drops at the bow and stern. Unpowered contacts keep the original population.

At each wet station resolve the incident flow relative to the hull. The tangent continues along
the hull. Turn only the inward normal component up and out, scaling its kinetic energy by at most
the ratio of dissipated drag power to the incident power through one beam by one hub depth, taken
as at least 5 cm. Small angular changes at the gravity time of the beam redistribute that energy.

Let L be the resulting upward speed. Limit the signed wave and wake speed w to [−L, L] to
model the portion of the rising or falling stream intercepted by the bow. Launch the sheet
at vertical speed `sqrt(L² + w |w|)`. Rising water carries its own kinetic energy. Falling
water spends the same amount arresting the descent. Adding signed speeds had introduced
a cross term, so a crest meeting the stem could throw an unreasonably high sheet across
a nearby observer. The launch speed at a station changes by at most gravity times the time since its
last sheet, so the crown climbs and falls as thrown water does and starts from nothing. Test the sum of the three squared components at a rising wave crossing
and again in still water. This model leaves the pressure load, boat, surface and foam stocks
unchanged.

Join neighbours from one emission in two arcs of three flight intervals each. One follows the
high edge. The other turns 40% of the vertical kinetic energy outwards so the water rolls away
from the flared hull. Both have the same speed and share the optical depth equally. Two ripples
carry the launch angle along the entry. The wet sheet reflects the sky and breaks up with time
since release. The free bow parcels follow the same waterplane and energy bound. They separate
partway up the arc, then drift with the wind according to drop size.

Height starts on the sampled wave plus wake. Horizontal attachment follows the presented hull on
held frames. The last measurement of elevation and exit speed lasts at most 120 ms. A dry station,
bank discontinuity or missing source interrupts the strip. Hardware clips the connected triangles
at the eye plane. Replacing just the hidden vertices with a blank vertex would
stretch a triangle across the lens. The Thrown water selection, parcel allocation and draw count
are unchanged. This bounded solution is independent of the proposed shared particle budget.

| Cause | From | What water knows | Built in |
|---|---|---|---|
| A hull's bow spray and its rooster tail | The body reaction that already sources the wake (WP6), along the line where the hull meets the surface, at the bow and at the stern | Where, the water's velocity there, how much is displaced and at what angle | WP38 |
| An impact | Impulse records (WP6) | Where, and the impulse | WP38 |
| A breaking crest in open water | The whitecap births (WP7) and the Gale crest (WP30) | Where a crest breaks, its speed and the energy it loses | WP40 |
| A breaker's collapse and the swash | The breaker section and the bore (WP13) | The line of the collapse and its strength | WP40 |

- **Kinds.** Water declares two [particle kinds](../PARTICLES/DESIGN.md#kinds-and-births) when a scene with
  the Thrown water capability is prepared: **drops**, which are heavy, fly and fall back, and **mist**, which
  is fine, hangs and goes with the wind. What each holds is the builder's, by eye against cue W13.
- **Births from records (WP38).** On each tick water turns each hull cause and each impact into
  [births](../PARTICLES/DESIGN.md#kinds-and-births), posted with the tick. A hull's births leave with the
  water's own velocity at the contact plus a throw outward and upward along the hull's side, and their count
  on each side follows what the reaction displaces on that side, so spray grows with speed, leans in a turn
  and ends when the craft stops. No side is fixed by rule: the side that displaces more throws more, and by
  eye that is the outside of a hard turn, where the hull slides into the water. An impact is one burst whose speed and count follow the impulse. Each birth names the level of the
  body it rose from, where its particles end.
- **Births from a field (WP40).** Crests and the breaker are held as fields on the GPU, so water writes a
  [birth field](../PARTICLES/DESIGN.md#kinds-and-births) beside its foam births, from the same breaking, and
  lends it. Nothing is read back.
- **Water that falls back** marks the surface as foam. Water adds to its own foam births round a hull cause
  and an impact, from the cause itself, because no particle is read. Rings from falling spray are not planned.
- **Nothing a game reads moves.** Every cause carries a stable ID and none depends on the camera. Thrown water
  never changes what a query returns (C04).
- **Its amount is the Thrown water setting**, which resolves to `PARTICLES`' budget. The budget is
  `PARTICLES` WP2's, so the link is built in WP40, which waits for it, and covers the spray of hulls and
  impacts as well as that of crests. In WP38, which waits only for `PARTICLES` WP1, the setting is off or on:
  every level but Off posts the same births, bounded by each kind's capacity. High resolves to a budget at
  which the Gale chase holds as much crest spray as WP36.3's recording. Off declares no kind and
  posts no birth. A scene whose profile leaves the capability out, or whose list has no `PARTICLES`, prepares
  nothing for it and draws as before.
- **The crest spray pass is retired by WP40**, and only by a look that is at least as good: WP40's inspection
  sets the Gale chase at High beside WP36.3's recording. If particles cannot match it, the pass stays, WP40
  ends `BLOCKED` with the views, and a planner decides. Whichever draws crest spray, it is the Thrown water
  setting's.

**The bar** is the spray Grand Theft Auto VI's speedboats, jet skis and airboats throw, and Sea of Thieves'
bow spray from the deck (cue W13).

### Reflection by ray (WP39)

The owner, 12 December 2026: "Ray-traced reflections on water: yes, try them, under the same quality-settings
rule." This overturns owner decisions 23 and 31 of [the module list](../ARCHITECTURE.md#owner-decisions),
which now carry these words.

**What a ray gives that the other providers cannot.** A mirror view is exact only on flat water and serves two
levels in a view. The screen's trace has only what the camera sees. A ray reflects scenery off screen on water
at any number of levels, so on channels, ponds, puddles and rivers; it reflects what moves where it is now;
and on rough water each pixel's ray follows that pixel's slope, which gives the stretched and broken image a
blur cannot. Grand Theft Auto VI is seen to trace reflections on rivers and small water and to keep the
screen's trace on the open sea, so inland and near water come first here too.

**The split.**

- *This module* makes the ray and uses the answer. A ray leaves the displaced surface along the reflected
  direction, drawn from the slope the water resolves at that pixel and the spread of the slopes it does not.
  Still water needs one ray a pixel and takes nothing from the history, so what it reflects is this frame's.
  Rough water takes one ray a pixel at a reduced extent and gathers over time and over neighbours with like
  depth and normal, in a history the water owns and resets as its other histories are, and drops a pixel's
  history where the hit's distance has changed. Digital Foundry called Grand Theft Auto VI's water "a bit noisy"; grain that reads as
  glitter on rough water is acceptable, and grain on still water is not.
- *`RAY-TRACING`* says what the ray sees: [the radiance at a hit](../RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8),
  from its WP8. It returns whether the ray hit, how far, and the hit's light: one flat colour for the object,
  lit by this frame's Sun with its shadow and by the sky, through the air along the ray.
- **What water does with the answer.** The ray gives where the reflected thing is. Its colour comes from the
  best source that has it:
  1. Where the hit point is on screen and the scene's depth there agrees, the scene's own colour at that
     point, as the screen's trace reads it. That is the full material, with lamps.
  2. Elsewhere, the radiance `RAY-TRACING` returned.
  3. On a miss, or beyond the reach, the environment reflection product.

  So the flat colour of a simplified hit shows only for what the camera cannot see, and the join between the
  first two is where an inspection looks. The result enters [the reflection slot](#optics) as its first
  provider, weighted by the same Fresnel term.
- **Where rays run, no mirror view is drawn.** A ray reaches everything a mirror view holds, so a scene
  resolved to a ray level declares no mirror view and pays for none. That is what makes a ray comparable in
  cost with the mirrors it replaces.
- Water is drawn after opaque geometry and is not in the structure, so water does not reflect in water. The
  craft and floats are scene geometry and are: `RAY-TRACING` WP9 puts them there, and WP39 gives each its
  reflection colour. The underside of the surface, seen from under water, is not
  traced.

**Where it runs.** On the Apple recipe on a Mac that traces rays, which this M3 Max is, as the upper levels of
the Reflections setting. The builder sets how many ray levels there are and what each traces, from
[`RAY-TRACING` WP8's cost record](../RAY-TRACING/PLAN.md) and by eye; the highest is in Ultra. On the portable
recipe, in Chrome and on a device with no ray query, those levels resolve to the mirror views and the screen,
and the resolved selection says so.

A fourth condition is the scene's. The radiance at a hit is met only in a scene whose every contribution
supports [candidate preparation](../RAY-TRACING/DESIGN.md#scene-preparation-and-maps-fallback-wp3), the water
included. [`RAY-TRACING` WP9](../RAY-TRACING/DESIGN.md#water-scenes-admit-ray-demand-wp9) gives it to the water
and to the water scene's craft and floats, in this module's files, and WP39 waits for it. `PARTICLES` WP1
gives it to the particle contribution, so thrown water and a ray level run together. WP39 keeps it for
whatever it adds to the water's prepared state. Where a scene holds a contribution without it, a game's own
for one, the ray levels resolve to the mirror views and the screen, and the resolved selection names that
reason.

A ray level enters High, or any default, only by a paired measured win
over the mirror views with the look at least as good
([the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md)), and that choice is the
owner's from WP39's record. WP39 promotes nothing.

**The bar** is Grand Theft Auto VI's reflections on rivers and small water (cue W14).

### What the later modules build on

Nothing in this section is built here beyond the seam it names. Mirror views, the view from under water
and the light in it are the shared system's, so a river and a puddle have them with no work of their own; surf needs long waves
and a still body, so neither has it. Each module is planned by its own `plan-module`
run from [its brief](../ARCHITECTURE.md#rivers-and-puddles), with the research and reproductions its mechanisms
need. A cue of theirs that a seam cannot carry is settled in the module list, with this module.

- **`RIVERS`: running water and waterfalls.** A river is a chart. Its level, current and loss come from a steady
  shallow-water solution over the bed from declared sources, prepared once and stored, never stepped in the
  frame. It adds the flow's roughness as gains, and births of foam from the chart's loss, through the rules above.
  A waterfall is a fall record joining two bodies where the flow leaves the bed: a sheet drawn with this module's
  optics and pattern, and a plunge that enters the lower body as impulse records and births. Its solver writes
  a chart's footprint, ends and join weights with its level, current and loss, to [the rules preparation
  holds](#the-water-map). What this module proves for it: a chart is drawn, queried, carries detail, foam and
  floats, and joins a lake and the sea under a swell and through their stages (WP9). What it leaves to `RIVERS`:
  how a river's reach answers its source's stage, which here stays as prepared, and whether a solved river's
  sheared flow is served by [the third way of carrying a cascade](#carriage-by-the-current).
- **`PUDDLES`: rain, puddles and wet ground.** A puddle is a basin whose stage rain raises and drying lowers, in
  hollows found from the bed. Rain rings are one more short wave layer. Wet ground is not a body: it is a wetness
  the ground's material reads, written by rain and by water that has left, which needs a ruling with the forward
  pass's owner. On a shore the waves wash, this module draws the sheen and the foam as its film, and the map
  gives each body's wave support, so the ground's material can darken the same sand and the two agree on one
  support (C07). What this module proves for it: a basin of any size whose stage moves (WP4, WP10), rings on water
  0.25 m deep (WP6), and the ground seen through thin water (WP8). What it leaves to `PUDDLES`, as a question its
  planner settles here with this module: two basins may not overlap, and a stage that would merge them is
  refused, so how puddles that overflow into each other join and part again, keeping each body's identity,
  stage and the rings and foam on it, with no rebuild or reset a viewer could see.

### Check that it can work

- **S1, S2 and the oracle, and time for the wave field.** In [the sea's design](../SEA/DESIGN.md#check-that-it-can-work).
- **W1.** A level over a bed, cut by the scene's depth, is how Crest and Unreal place lakes; the hollow round a
  seed is a flood fill with a closed form on simple beds, which WP1 tests. Unrun on the GPU.
- **W2.** Part I gives the gains above, and part L the waterline's travel under the limit with a swash depth,
  against its closed form, with the pinned waterline of the limit alone beside it. That a lake reads right with
  the short layers alone, and a beach with a swash and no shoaling, is unrun on the GPU; WP4 is the first look,
  and [risk 12](#risks) covers a beach that reads wrong.
- **W4, and waves at depth.** Part H measures the selected step, the blend of ladder depths, as an operator on
  each wave vector and as fields over beds that vary, in steps of 1 and 8 ticks; [its table](#interaction-waves)
  is the envelope. Part J measures dry ground: one transform passes 3.2% of a pulse across a 2 m bar, a solve
  for each region passes nothing, and thin land inside one region passes what that section declares. Both are
  1D sections in f64, so a field constant along a straight shore; neither is a GPU measurement.
- **W6.** Part K: the map's function with joins, on a grid of an island with a lake, a channel and the sea,
  through the lake's and the tide's ranges under a swell crest, against taking one body over another. Then the
  assembled surface, the level plus each layer after its depth limit, either side of ends from 4 m deep to
  none, with the swash depth from the row against one kept for each body, and beside a mouth with backwater
  from the reach against the still level. It is the specification's arithmetic in f64; the drawn surface is
  unrun.
- **S3.** `wake_proof.py`, with a Gaussian stand-in for a 6 m hull. Transverse wavelength at 3 and 6 m/s: 5.72
  and 23.44 m against `2πU²/g` of 5.77 and 23.07 (−0.8%, +1.6%). Ridge half-angle at 3 m/s (Fr 0.39): 20.9°
  against Kelvin's 19.47°; at 6 m/s (Fr 0.78): 9.6°, narrower as Rabaud and Moisy report. With the source removed
  a tracked crest moved 6.00 m in 2 s, its phase speed, and after 10 s waves had left through the border with no
  wrap. Two banded levels against one fine level through a 60° turn: 2.2% RMS.
- **S4.** The foam spike's blind verdicts: the stochastic sampler removed the repeat; biased onset with swept
  birth gave caps at gale, fewer at fresh breeze and none on a glassy sea. Its open defects are the look work
  named above. Part M: the swash's carriage on parcels and on 0.25 m foam cells, on plane beaches under regular
  waves and two trains, against the current's and the wind's drift alone, which moves nothing. It is a 1D
  section in f64 with no births, ageing or spreading; how the carried foam looks is unrun, and WP7 is the first
  look ([risk 17](#risks)).
- **S5.** Every light term reads a product `ATMOSPHERE` WP5 lends in physical units, so a seam with terrain can
  only come from the sea's own shading. The one input that is not physical, the copied scene colour, is turned
  back with the lookup and scale that wrote it: in part E the converted gather gives the true stored colour,
  1.142, where the copy used as radiance gives 0.354 and the copy with only exposure divided out 1.001. The
  receiving rectangles are tested in part C against rays reflected and refracted on the CPU, for cameras 1 to
  40 m up, bodies 12 to 100 m off, and seas from flat to 3 m of amplitude with a 20° allowance: in 36 cases, no
  ray that met the body came from outside its receiving rectangle, and in every case some came from outside the
  body's own rectangle, 92 to 2,010 of those sampled. The design review's case, a 2 m body 20 m from a camera 2 m up, is among them.
- **S6.** Unrun. `EFFECT-GRAPH` WP3 proves motion and reactive reach reconstruction; how the sea looks after it is
  first seen in WP10.
- **Hitches.** Parts A, B and D, reported under
  [time](#time-content-functions-and-state), [interaction waves](#interaction-waves) and
  [whitewater](#whitewater).
- **W3.** Unrun. Regional copies and screen-space reflection for water are what Unreal, HDRP and Far Cry 5 ship;
  the units are the sea design's part E. WP8 measures the copy and the march where they fill the view.
- **W5.** Run in WP9. Two cross-faded samples carried along a flow are Portal 2's and HDRP's, and carry the foam
  pattern; the pulse they can show is [risk 13](#risks). On a wave they turn its phase back, so the cascades
  are carried in [three ways](#carriage-by-the-current), the third a declared approximation.
- **W7.** Part N: the lag from an eikonal solve against Snell's closed form on a plane beach, the blends
  between wavelengths and between stages, and an island, where the transformed wave meets every shore from
  the sea and the exposure calms the lee. Part O: the break point against Komar and Gaughan, sets, a thrown
  section that overhangs without crossing itself, and the swash's closed form with the transform on. All are
  f64 arithmetic on sections and small grids. Part U: a lake that land encloses, with no path to the bed's
  edge, takes its lag from its own waterline and its exposure from the fetch upwind. Part V: the plain
  iteration's misses under a lip. Part W: the two blends together against the dispersion relation and against
  the solve itself. Part X: the cut for the highest surface, on a straight section, on crossing trains and on
  a beach, against a cut eight times finer, with the throw reach held to every throw. That the section reads as a
  breaking wave is the WP13 inspection. The inner swash profile has one zero on a rising transect with
  constant gains: for `d ≥ −s`, its slope in signed depth is `1+c·q ≥ 1−c > 0`. In the overlap both profiles
  have positive thickness, so blending keeps the sign. The model cut and motion inspection cover the joined
  result ([risk 20](#risks)). The example's lake is too small to raise long waves, so WP12 and WP13
  prove it in the model and on the GPU against the model.
  [Part AA](../../../.orchestrate/evidence/WATERS/WP19/query-reach-study.md): the cut in the island's gale,
  in f64 at `6bad9e6e8`. The reach is 87.5 m and no node is displaced further than 20.2 m; of 1,600 random
  columns over the breakers 17 hold three surfaces or more, and the whole cut is 495,000 nodes a column.
  [Part AB](../../../.orchestrate/evidence/WATERS/WP19/coarse-rule-study.md): which coarse cells the cut may
  leave out, on the same gale. Part AA's fixed margin of 0.5 m loses the highest surface at the design
  review's column and at 91 of 47,657 columns under folds. A margin of 0.5 m plus the cell's corner spread
  holds every fine node of 294,400 coarse cells at 40 times with 1.7 times to spare, and loses no surface at
  51,658 columns, at about 480 fine nodes a column in the breakers at large and 2,300 under a fold. One bed
  and one sea, on the CPU: that the dispatch then meets the age contract is unrun, and WP19 is the first run.
- **W8.** Part P: the mirror lookup against exact reflected rays in a vertical section. A second draw of the
  scene is what Unreal and GTA V ship for water. `SCENE-VIEWS`' own design owes the proof that Thrum's
  renderer can draw one; nothing here runs it.
- **W9.** Part Q: Snell's window and the Fresnel split from beneath, and the scattered light's closed form
  against a numerical integral. The lens test reads the function the surface is drawn from, so the line on
  the lens and the drawn surface cannot part. The look is unrun; WP15 is the first.
- **W10.** Part R, reported under [light under water](#light-under-water-caustics-shafts-and-the-meter):
  light conserved, contrast by depth and wind against a reference, the ladder between its rungs, and the
  substitutes. One sinusoid is brightest 12% deeper than the paraxial focus its curvature gives. It is a
  vertical section in f64, so a net of lines and not of cells. That the net reads as sunlight on sand is
  unrun; WP16 is the first look.
- **W11.** Part S: where shafts stand, and the march against a fine integral. A section with one water
  type and no hull. Part S3: how far the beams stand out by the lens's depth, at two Suns in a clear sea and
  a murky lake, in the same section; its lake's `c` is assumed, and both its waters are more opaque than the
  example's dive draws, where its shares about halve ([WP26](#beams-in-shallow-water-wp26)). Under a hull the marched part is the equation's own arithmetic, negative where the
  beam is blocked ([light under water](#light-under-water-caustics-shafts-and-the-meter)); WP16
  tests its place against the bed's shadow and not its size. The look, and noise under reconstruction, are
  unrun; WP16 and WP10 are the first.
- **W12.** Part T: the light at the lens by depth for three water types, and how far the picture darkens
  for each share. Arithmetic; the descent is unrun.
- **The surface's read of the field.** Part Y finds where resolved waves become statistics, for a camera 2 m
  and 40 m up under the example's 75° view: by the footprint's longest side, and through a 16x anisotropic
  footprint over full mip chains. The longest-side rule places the change about 600 m out and 61 pixels under the
  horizon from 40 m up, where WP2's first build showed a smooth belt of 50 to 70 pixels. Part Z measures how wide
  a crest's turn is drawn on one trochoid at the example's contraction of 0.85, from a fixed world grid and from
  rest places moved forward, at texels and vertex spacings of 1 to 8 m. Both are f64 arithmetic on a flat sea in
  `surface_read_proof.py`. How the sea then looks is unrun, and WP2.2 is the first look.
- **Cost.** WP2's first record measured the inverted cache. The forward cache is unmeasured, and WP2 records it.

## The system as it runs

| State | Owner |
|---|---|
| Spectrum, components, cascades and their f64 evaluators | `thrum-sea-model` |
| The [tick-committed wind and swell transition](#live-wind-and-swell-wp10) and the wave field's GPU passes | `thrum-sea`. WATERS extends both sea crates after SEA's last work package |
| The map and its function, joins, shore margins and what preparation refuses; gains and the swash depth; the shore transform's lags and exposures and the breaker section; the labels of a window's regions; the f64 surface model and the conformance model | `thrum-water-model` (this module), no GPU dependency. An f64 reference of the interaction waves or the foam is a diagnostic a builder may add, and is not required |
| The map on the GPU, the surface from both sides, optics, the mirror lookup, the view from under water, the caustic field and its Sun-path factor, shafts, interaction waves, foam, the query ring | `thrum-water` (this module), one effect on `EFFECT-GRAPH`'s seam, which declares the wave field's passes with its own |
| Mirror views: the second draw of the scene, its culling, light, air and targets | `SCENE-VIEWS` |
| Body declarations, the bed, presets, water types, the craft and floats, hull footprints, foam pattern, body integration, controls | The example scene `examples/water` (package `water-scene`); never in engine crates or their tests |
| Stages, state commit, cadence, knob list; the tick stage and its submission | `EFFECT-GRAPH` |
| Sky, Sun, aerial, reflection product, cloud factor, the direct-Sun path a Sun-path factor joins, the lent Sun visibility | `ATMOSPHERE` |
| The exposure meter and the camera request's medium factor | `APPLE-PRESENTATION` (V4) |
| The light factor at a camera, and the caustic reference | `thrum-water-model` (this module) |
| Motion and reactive targets, history, reconstruction, the governor | `APPLE-PRESENTATION` |
| The foam pattern's residency | `CONTENT-LOOP` |
| The shell, typed controls, parameter files | `CREATOR` |

**A frame, in order.** `upload` takes the page's body records, impulses, stages and wind, and the
long-wave phases and loop time for the frame's `t`. At `simulate`, the force cascades are evaluated at
`t` every frame. The visual-only cascades, field cache and caustic rungs run at their selected cadences.
`simulate`, only on a frame that advances the tick: the interaction step with its sources, region by region; foam births and
transport. `SCENE-VIEWS` draws
the mirror views the water asked for. Forward, sky and stars draw, and what lies under water takes the
Sun-path factor. `after-opaque`: the gather, where a reader needs it; the shafts' march and the composition of
pixels under water; the surface, body by body. Reconstruction, tone and present follow. On submission the
water commits its tick and each endpoint's tick. A scene without a capability runs none of its steps.

**A tick, in order.** Outside the frame, in each advance of the frame host, before that advance's view: the
query's tick pass takes the posted points, dispatches the batch against the state the last submitted frame
left and copies the answers to the ring, in a submission of its own. With nothing posted there is none.

**The example scene** is a `Game` on `thrum-app`'s shell with a ticking world of its own, as `examples/v1-game`
is. It uses `thrum-controls`, a parameter file and `./dev scene examples/water [--web]`. Its island has a beach
of about 1 in 10 facing the trade swell, a headland and a lee shore. The bed comes from the opaque terrain's
triangles. The lake sits about 300 m inland, above the sea and under a ridge, with a second hollow beside it
and a rim above its highest stage. The example has a pond and adds a tree on the lake's bank for the optics
views. It enables surf in WP13 and uses a labelled cloud-shade stand-in in WP8, following
`examples/v1-game/src/environment.rs`.

WP9's hand-authored channel is the example's stand-in for the `RIVERS` chart. It leaves the lake through an
outlet cut in ground above the lake's highest stage, quickens in a narrows, and falls below the lowest tide
at the mouth. At low tide the mouth is shallow enough for the depth limit to hold the swell. The island's
ground, craft, floats and foam pattern belong to the example, which makes them or copies suitable material
from [Broadsides](#what-broadsides-offers).

**Creator journey.** A scene adds the water contribution with a profile that names its capabilities, and declares
its bodies, each with its stage's range: a level for a sea, a seed and a level for a lake, a chart with its ends. A scene with ground gives the bed, or the triangles
to build it from. A scene that floats things puts body records in its tick page and reads answers from the
mailbox. Changing wind, swell or a stage needs no rebuild. Changing the profile or the bodies rebuilds the water
and resets interaction waves and foam.

## What WATERS asks of other modules

Settled in [the module list](../ARCHITECTURE.md#seam-rulings-for-waters), built by this module's builder after
`EFFECT-GRAPH:WP3` is Done, with `EFFECT-GRAPH`'s items unchanged and its tests kept passing:

1. An `after-opaque` pass may write scene depth (WP2).
2. An effect's own pass may read scene colour and scene depth as textures and write only the effect's targets
   (WP8).
3. Whatever the shell, the page, the scene packaging or the capture tap assume of the V1 game or of the sky
   kit's still world is made a property of the game (WP2 on the Mac, WP3 in Chrome).

4. A mirror view of the scene, drawn by [`SCENE-VIEWS`](../ARCHITECTURE.md#scene-views), a new module with its
   own design, and not by this module's builder (WP14). The interface is
   [above](#mirror-views-scenery-the-camera-cannot-see): what water asks for, and what the view holds. The
   rest of the design does not wait for it: WP14 is the only work package that needs it.

5. A Sun-path factor from the water on the forward pass's direct Sun, read at a receiver's own position
   beside the cloud factor, with the point at which a receiver under water reads its Sun visibility (WP16).
6. The scene's Sun visibility at a world point, lent with the environment products as one tap, for the
   shafts' samples (WP16).
7. A medium factor on the incident light the camera's meter reads, which the camera request carries, 1 by
   default (WP16).

8. A stage for the body query that the frame host submits every tick, whether or not a view is drawn (WP19).
   [`EFFECT-GRAPH` WP6](../EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6) builds it, and this module's builder
   moves the query to it.

5 and 6 are settled with `ATMOSPHERE` and 7 with `APPLE-PRESENTATION`, as
[rulings 5 to 7](../ARCHITECTURE.md#seam-rulings-for-waters). With no water provider and a factor of 1,
every scene composes the shader text and draws the bytes it does today.

Asked on 12 December 2026 and settled in [track 11 of the module list](../ARCHITECTURE.md#track-11-water-to-the-bar-of-grand-theft-auto-vi):

9. An owner for particles that reads [the causes of thrown water](#thrown-water-spray-and-splashes-wp38):
   [`PARTICLES`](../PARTICLES/DESIGN.md). WP38 waits for its WP1 and WP40 for its WP2, which holds the budget. `thrum-water` may
   depend on `thrum-particles` for the types of a kind and a birth, and never the reverse.
10. The radiance a reflected ray sees, callable from the water's own pass:
    [`RAY-TRACING` WP8](../RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8), for WP39. Owner decisions 23 and 31
    and the matching assumption in `SCENE-VIEWS`' plan are reversed there.

`SEA` is asked for nothing. The shore transform extends `thrum-sea`'s field cache and `thrum-sea-model`
after `SEA`'s last work package, when both crates are this module's, with `SEA`'s tests kept passing. One change
reaches a `SEA` test, and WP2 makes it: [the forward cache](#the-surface-and-the-frame-contract). `SEA`'s
`ambient_gpu` test compares each cache texel with the model's evaluation at a world point, which inverts the
map, so it pins the inverted form. The cache's oracle becomes the model's forward evaluation at the texel's rest
place, held to the same 2 mm in height and 0.002 in slope. The query's oracle, its test and every other `SEA`
bound are unchanged. The cascades and the cache become filterable textures with mips, in place of storage
buffers, so the sea needs fewer storage buffers a stage.

If `EFFECT-GRAPH` WP3 as built already allows 1 or 2, nothing is added. Everything else is used as built: the
lease of one linear 2D texture, the lent environment products and cloud factor, the temporal contribution, the
typed controls and parameter files. The map's textures are this module's own resources. Nothing is asked for the
bed: the game gives it.

## Cost account

Estimates, unmeasured, at a 60 Hz tick. Broadsides' comparators are measured there, not here. The wave field's
rows are in [the sea's design](../SEA/DESIGN.md#cost-account).

| Work | Rate | Size | Estimate | Broadsides |
|---|---|---|---|---|
| The map | Prepared; read by every water vertex, pixel and query | Level, bed and current on each body's grid: a 1 km square at 1 m cells is about 16 MiB | One more read set in the surface pass | |
| The shore transform | Prepared; read by the field cache and the query | For each still body with long waves: 8 directions × 6 wavelengths × its stage samples, on the bed's grid, and 8 exposures; for enclosed water the source and the exposure come from rays over the bed at preparation, as the sea's exposure does. A 1 km bed at 4 m cells with a 2 m tide range is 240 layers of 250², about 30 MiB at 16 bits, and the bed's min-max pyramid about two thirds of the bed's own bytes. Solving them is CPU work at preparation, which WP12 records | In the frame, for a cache texel over a bed, a few reads for each direction and wavelength in use where there were none, and the section's table; WP13 records it | |
| The surf field cache | Frame, with surf in the profile | One sample for each node of the surface mesh and of the distant shore's lattice, about 550,000 on the island. For a node on the bed: the transform's table once for each distinct bed cell and stage its sheet reads, 56 texels a cell at a stage sample and 112 between two, whatever the number of components, then one pass over the long components at each place the sheet is summed, which gives both presentations where the stage has not moved. An interior node reads one cell and sums once. A swash node sums again at its contour, in that place's cell; a node beside a cell's edge reads the lags across it; a ring-edge node reads and sums at its two coarser nodes; a previous presentation at another stage reads its own. For a node no triangle in view uses: nothing | Unmeasured as designed; [WP21](#a-surf-view-a-running-game-can-afford-wp21) builds it so and records the reads of each kind. As WP13 built it, 93 ms to 97 ms a frame at the beach in a gale: each of 64 components read its own 12 to 24 texels, in each of two to six evaluations a node, for every node whether drawn or not | |
| Bore decay and swash | Field-cache evaluation on frame pages and direct sheet evaluation on query ticks, on supported shores with exposed long waves | Up to one extra long-wave sum at the contour per eligible sample, with reuse where samples share a contour reference at the same time and stage. The overlap adds local arithmetic and a bed lookup if the displaced bed value is unavailable | Use the existing map, surf preparation and field-cache path. Reuse derived samples for surface and foam where their time and footprint coincide. No new solver, per-frame upload or readback. WP13.12's paired run covers field-cache and query cost, including any prepared data or sample storage | |
| Interaction waves | Tick | 2 × 256². For each region, one complex transform forward and one back for each ladder depth in use: two transforms a level over deep open water, up to 16 solves a level at the profile's bound. Labelling a window's regions is CPU work when a window moves, prepared ahead of its tick from WP48 | Under 0.2 ms over deep water; about 0.7 ms at a shore with six depths in use; more at the bound, which WP6 records with the count of regions and solves | About 3.8 ms a tick in its lake, as an interval |
| Foam | Tick | 2 × 512² × 4 stocks. The swash's drift reads the surface's rate and slope at cells on a shore, where births already read the field | Under 0.2 ms | About 2.2 ms for first deposition |
| Query | Tick | Up to 2,048 points, 48 B each. A point within reach of a crest that may be thrown costs the cut, coarse to fine: for a body, the nodes of a 2 m lattice within its points' throw reach, then for each point the nodes of the 0.25 m lattice in the coarse cells that can stand over it, where a plain point costs a few evaluations. In the island's gale that is about 7,800 nodes a body and 480 a point, 2,300 a point under a fold: about 86,000 a tick for eight floats in the breakers and 174,000 with every station under a lip, where the whole cut measured 47 million and 18.9 s | Under 0.1 ms with no point in surf; WP12 records the model's cut, WP13 a tick with every float in the breakers and WP19 that tick again with the game running; 96 KiB back | 0.03 ms |
| Gather | Frame | The rectangles its readers need: nothing on an open sea with no body, the screen where see-through or mirror-still water fills it | Proportional to the pixels copied; a whole-screen copy is one pass ended on a tile GPU | A whole-scene copy and a 3 ms trace |
| Body and scene rays | Frame, inside the surface pass | Water pixels the mask marks: two ray-against-box tests for each marked body; a bounded march where a ray meets a box or the water is mirror-still | Unmeasured; WP8 records it on a calm sea and in a gale with zero, one and nine bodies, and at the lake | |
| Mirror views | Frame, by `SCENE-VIEWS` | Up to two views of the scene's opaque geometry, each a quarter of the main view's pixels | The scene's own draw again for each view, less what its owner cuts. Unreal reports a planar reflection at up to half a frame at full detail, and GTA V ships one at 240×120. WP14 records it with no view, one and two | |
| The mirror lookup | Frame, inside the surface pass | Water pixels of a body with a view: three reads of the image and its depth | Less than the screen-space march it replaces there | |
| Under water | Frame, only while [admitted](#under-water) | The lens cut's few nodes, the lens test for each pixel, one composition for each pixel under water, and a whole-screen gather | Of the order of the surface pass's own pixels; WP15 records it half under, wholly under, and dry over a live wake, where it is admitted at any height | |
| The caustic field | Frame, while water with caustics is in the window and, from WP44, the Sun is up | 13 rungs of an 18 m window at 3.5 cm cells; the rungs from 2 m down are drawn from coarser grids, since their blur is wider than a cell | About 1.8 million vertices and 13 small passes a frame, then a blur of each. Unmeasured; WP16 records it, and the rung count, the window and the cadence are knobs | |
| The Sun-path factor | Frame, inside the forward pass | One read of the level for every opaque fragment in a scene with caustics, and two rungs for one under water | One texture more in the forward fragment stage, counted against the capability record | |
| Shafts | Frame, only while a pixel of the lens is under | Pixels under water at half the render extent each way: 16 steps, each two rung reads and one Sun-visibility tap | Unmeasured; WP16 records it | |
| Surface | Frame | Water pixels at the render extent, about 200 k vertices for the sea and tiles for each other body in view; one read set for the map and each wave layer, two for interaction waves and foam | The largest term; WP2 measures it | 10.5 ms at 1440p after the copy |
| Memory | | Interaction, foam, the query ring, the map | About 20 MiB and the map, and the gather target, whose layout is the builder's: addressed by screen position at 2560×1440 it is about 44 MiB | |

Interaction, foam and query work lands on alternate frames at 120 Hz, so both frame kinds are recorded.

**Depth before shading at a breaking shore.**

At the waterline many folded waves can cover one pixel. In the Apple
tile recipe, for a single mapped sea with a wave cache, plunging surf
and an optical gather, replay each visible index range for depth just
before drawing its colour. Keep both draws in the existing water surface
pass. The portable recipe, tidal grids, mixed maps, rivers, falls and
surfaces without plunging surf keep the single draw. The wave solver, optical paths,
coverage and underwater lens are shared.

The first draw masks all colour attachments. Use the same vertex entry,
[an invariant raster position](https://www.w3.org/TR/WGSL/#invariant-attr),
reverse depth and the same winding and bias. Check ownership and hull
exclusion. The optical sheet fully covers its background at 95 mm of
contact depth. Require that depth over the bed and behind the incident
pixel where the gather can shorten it. Defer pixels with a possible
refracted body hit. Foam and the underside can only raise coverage.
The ordinary draw still tests every contact and accepts equal depth.
Retain the original range order so that a translucent near edge can
still take the colour of the earlier ranges behind it.

This doubles vertex submissions for the eligible ranges, adds two
pipeline switches per range and repeats the map and hull
tests. It needs no new texture, depth copy or pass boundary. The
submitted report gives colour and replayed index counts separately.
A five-second Metal development trial on M3 Max, High, MetalFX from
1280 × 720 to 2560 × 1440, measured the median water surface interval
in a squall at 13.82 ms between single-draw controls of 34.92 and
35.80 ms. The full timed GPU span was 47.37 ms between 75.20 and
73.41 ms. These intervals can overlap. The run shared the machine
and missed the 30 fps floor. Keep the recipe selection explicit.

**Records and tripwires, never gates** ([brief](../VISION.md#goal-and-exit-rule), decision 3). `scripts/water_cost.py`,
created in WP2, takes a paired record of one scene at one view, capture off: the scene with the water and with it
absent, on tick frames and on repeat frames, giving the whole frame, each water pass's GPU time by name, the bytes
of each resource and the load on the machine. A record trips a wire when the whole frame is over the display's
refresh interval, when a pass is about 25% or more over its last comparable record, or when a cost grows faster
than the work that was added. A tripped wire is investigated in the work package that tripped it, and the record
says what was measured to find the cause and what was fixed or left as a follow-up in the log. Visible stutter is
judged in the `realtime` inspections.

The ambition is the display's full refresh, with a floor of 30 frames a second (the owner, 12 December 2026).
[Speed at each preset](#speed-at-each-preset-wp37) holds the measured account of 8 December and what WP37
does with it; whole-frame tuning beyond the water is the later performance phase. These
routine measurements are tripwires. WP20 has a separate owner-requested [unloaded cost decision](#breaking-surf-seen-from-the-beach-wp20).
`water_cost.py check` measures the scene again and fails only when the scene cannot be measured, when the
committed record lacks part of what a paired record holds, or when a wire the record trips has no investigation
beside it. From WP41 the investigation is the builder's, and `check` measures only when no record on file is
still current ([answered by the builder](#a-cost-tripwire-that-trips-is-answered-by-the-builder-not-by-the-script-wp41)). The lead measures presented cadence once in WP11.6, after WP34 and all other changes to the
qualified assembly have merged. Both capture-off release arms use the same merged revision, cooked
store and built-in panel in one quiet window. The other WP11 items are proved before that window.

**The query's age is a contract and not a cost figure.** A game reads it: an answer older than the declared
maximum is unavailable, and the float it was for falls back to a surface that is not the one drawn. Decision 3
is about performance figures, and what a query answers a game stays tested
([the settings](../../../ORCHESTRATE.md#what-is-proved-and-how-hard)). So
`water_cost.py running` is a second command beside `check`. It runs a scene with its ticks following the wall
clock, the bodies posting every tick and nothing waiting on the GPU, and fails when an answer is unavailable,
when a body falls back, or when a read blocks. It reports how many ticks late the answers arrived, which
decides nothing. [WP19](#a-surf-query-a-running-game-can-use-wp19) uses it.

### WP10 surface, lens and caustic cost at 1440p

At 120 Hz the entire V1 frame has **8.33 ms**. The lead reports roughly 22–24 ms for the 1440p sea.
Even 22 ms spans almost three refresh intervals. Use an uncontended water-absent frame at the same station
to estimate the time available to water after the rest of the scene. Report the absolute overrun when the
control already spends the interval. WP10.11's Gale record provides a same-view comparison. Its checkpoint
completion bounds and the shared-load dive timings cannot price an individual shader change.
[Checkpoint timings and diagnostic trials](../../../.orchestrate/evidence/WATERS/WP10/resume-next/review.md)

| Work on the checkpoint | Cut to try at authored quality | What the comparison must retain |
|---|---|---|
| Surface geometry repeats row and field evaluations at mesh transitions. Shading can evaluate 16 reflected-sky samples per lit water pixel. | Reuse the coarse endpoint samples and their rows at the seam, skip the fine evaluation where it is wholly replaced, and measure geometry and shading separately. If shading dominates, reuse the prepared environment response where it reproduces the resolved and unresolved slope lighting. | Displaced shore and crest motion, low-Sun glitter, the transition to the horizon and live wind response. |
| The underwater composition, underside and shafts each look up the highest displaced face over the lens. Each lookup can traverse the whole candidate list. | Bin the submitted faces conservatively over the projected lens footprint or resolve the highest owned face once per lens sample and share it among the readers. Keep the exact edge test, folded-sheet maximum, coverage and overflow path. Measure preparation, reads and composition together. | Both directions of the split lens beside the hull, silhouette depth, and the overhead opening. The face-bounds patch in the handoff is a comparison arm. |
| Each caustic rung samples the map, wave field and wake and derives the same incident normal and refracted slope again at nodes with the same footprint. | On each scheduled field update, evaluate the common ray origin and slope once per node **per distinct grid spacing**, including the guard cells. Project that ray to each rung's depth and keep its landing, additive folds, filtering and mips. Rebuild from the same window, body, field, wake and Sun inputs as the original draws. | The single shared light field for the bed and shafts, its net contrast and motion, and its world-space coverage. Count the extra storage, writes and reads. Omitted caustics allocate and run none of them. |

Warm the checkpoint and candidate on the same adapter and build settings. Take alternating capture-off timings
on portable Metal for the Trade beach, lake crossing and Breeze bed/shaft views at 2560×1440 output, the
same internal extent (1280×720 in the retakes), camera, forcing, sample sequence and authored knobs. Use
hardware Chrome timestamps on the corresponding routes where exposed. Keep backend results separate.
Record median and p95 whole GPU span and named pass times, separating tick-advance and repeat samples.
Measure the history correction on its own before integrating the cuts, so its work is visible in the total.
Where lens draws share a surface pass, use matched diagnostic arms to isolate their incremental cost.
Include all prepasses and filter work in each comparison. Record CPU submission, cadence, adapter, load
and timestamp availability separately. If the portable recipe refuses timestamps, time the same passes
with Metal GPU counters on the same workload. Verify that competing GPU jobs have drained for the timing batches.
An exclusive slot alone did not establish that in the handoff. A completion bound, observer frame count or
sum of pass medians cannot establish a whole-frame GPU time.

Retain cuts that reduce repeatable GPU cost and keep the named views intact on both hosts. Record rejected
trials and the remaining frame cost against 8.33 ms. A smaller draw or a weaker seabed net changes the
workload. The budget is a tripwire under V1 decision 3. Only the comparative timing needs uncontended GPU
use. History tests, shader work and the ordinary elapsed-time motion inspections can proceed on a shared machine.

## Risks

1. **The surface pass costs too much.** Early sign: WP2's record, and WP4's with the map's reads and several
   bodies. The plausible wrong fix is dropping layers from the pixel shader. The designed ones: fewer texture
   reads through packing, cascades fading to moments sooner, and a coarser mesh. The work package tries the ones its
   record points at and records what each did. Building goes on either way.
2. **A 160 m repeat shows from 40 m up.** Early sign: WP2's vista capture. Fallback: a larger first patch under a
   profile the portable limits still admit, designed in `SEA` first.
3. **Chrome refuses a format, count or binding the Mac accepts.** Early sign: WP3, the first real Chrome run. The
   map adds float textures and the surface more reads; both are counted against the capability record in WP4.
4. **Self-interaction through the query.** A body bouncing on its own wake. Early sign: WP6's craft at rest must
   settle. The dent correction is the design's answer; the wrong fix is filtering the craft out of the wake.
5. **Foam reads as grit or cutouts**, the spike's open defects. Early sign: WP7's first captures. The mechanism is
   settled; the look is tuned against the inspection list, and three failed looks on one cue go to the log.
6. **The water writes depth and a later effect disagrees.** `CLOUDS` is planned after this; the ruling fixes the
   order.
7. **The example's shell glue is larger than the water.** Early sign: WP2. A ticking entry in the sky kit is a
   proposal to `CREATOR` in the log, not built here.
8. **Rays cost too much where they fill the screen**: receiving rectangles in a gale, or a mirror-still lake.
   Early sign: WP8's record. The designed remedies are a shorter reach, fewer steps and a lower mirror limit as
   slope variance rises, since rough water blurs a reflection away, and marching at a lower resolution. The wrong
   fixes are a march over every water pixel at every roughness, and a second render of the scene.
9. **The wave field costs more every frame than the reads it saves.** `SEA`'s risk; its cadence knobs are the
   remedy.
10. **A whole-screen gather costs a pass on a tile GPU wherever shallow water fills the view.** Early sign: WP8's
    record at the lake. The designed remedies are a gather at a lower resolution with the full-resolution depth
    kept, and a sight depth that shrinks the see-through region. The wrong fix is dropping the bed from view.
11. **A reflection whose source the screen cannot supply falls to the sky**, and reads as a hole in a lake under
    a hill, a patch behind a tree or a line where a fade ends. Early sign: WP8's pan and its stills round the
    pines, which are built before the mirror view. The remedy there is [one colour by one weight](#optics): a
    factor of the weight for each way the copy runs out. The wrong fix is a further case in the shader for the
    place a review named. WP8's first four reviews each met an edge that the last such case had made: a fill
    taken from beside a hidden bank, a cutout, then a seam where two fades met. The mirror view of WP14 is the
    real remedy.
12. **A beach without surf reads as a pond's edge, or its swash as a tide.** Early sign: WP4's and WP7's captures,
    which are built before surf. The designed remedies there are the swash ratio, which sets how far the
    waterline travels, the foam born through the band, and the film's sheen. The wrong fixes are a waterline
    animated apart from the waves, which the query would not know, and foam painted along the shore. Surf, in
    WP13, is the real one.
13. **The carried detail pulses** at the carriage's period. Early sign: WP9. The designed remedies are a period
    varied from place to place and a longer one where the current is slow. The wrong fix is a single scrolled
    sample, which smears.
14. **A later module finds a seam wrong.** Early sign: `RIVERS`' or `PUDDLES`' planning. WP9 proves the chart on
    a stand-in so that the seam is tried before a solver exists.
15. **Regions and depths multiply the interaction step.** Early sign: WP6's record at the lake's shore, with its
    count of solves. The designed remedies are the profile's count of solves and, on the far level, a coarser
    ladder with its measured envelope stated. The wrong fix is one transform over land and water.
16. **The film fights the ground or floats over it.** Early sign: WP7's captures at grazing angles. The designed
    remedy is its depth bias and a bed built as [the map's](#the-water-map) is, from the highest ground in each
    cell. The wrong fix is drawing foam into the ground's material here, which is `PUDDLES`' seam.
17. **The swash gathers its foam into one hard line**, or strips the sand behind it bare. Early sign: WP7's
    captures of the beach. The designed remedies are the stocks' own spreading, births under the whole sheet,
    and the drift's bound. The wrong fixes are a pattern scrolled up the beach, and foam drawn at the waterline
    from the present wave shape.

18. **A breaking crest tears or stair-steps**, because the section stretches the sheet past what the mesh
    resolves. Early sign: WP13's captures from 40 m and from 1 km. The designed remedies are refinement along
    the band where the breaking index passes 1 and the throw's fade with the mesh's spacing. The wrong fix is taking
    the throw out everywhere. WP20 keeps the accepted close lip as a regression control and resolves the
    same section along a connected front at the handoff. For a suspected depth fault use the nearest
    branch of the new sheet on the affected target. [Breaking surf seen from the beach](#breaking-surf-seen-from-the-beach-wp20).
19. **The lag shows**: a step in the swell where the bed begins, or a jump as the tide crosses a sampled
    stage. Early sign: WP13's tide sequence. The designed remedies are a wider border at the bed's edge and
    closer stage samples. The wrong fix is holding the lag at one stage. In a lake the same sign is a crease
    downwind of a point on its upwind shore; the designed remedy is the run of deep water at the source that
    part U measures.
20. **A steep ridge marches ashore or a dry gap opens behind the bore.** Early sign: the front stays high and
    the cross-shore cut dries and wets again before the final waterline. WP13 keeps the offshore pitch and
    tapers the bore into the [bounded swash profile](#surf-the-shore-transform-and-the-breaker). Inspect
    the bed crossing before tuning foam or mesh density. A live window remains the fallback under
    [the candidates](#surf-mirrored-scenery-and-the-lens-decided-against-the-cues) if the shared profile
    cannot deliver the cue after visual review.
21. **A mirror view costs a second scene.** Early sign: WP14's record. The designed remedies are its extent,
    a shorter view distance and coarser detail, which are `SCENE-VIEWS`' to offer, and one view in place of
    two. Ray query on the Apple recipe is the later one. The wrong fix is dropping the lake back to the
    screen-space trace.
22. **Reflections swim or ghost under reconstruction**, because the water's motion is its surface's and not
    its reflection's. Early sign: WP14's pan. The designed remedy is reactive coverage where a mirrored
    reflection is most of a pixel. The wrong fix is taking the water out of reconstruction.
23. **The line on the lens flickers, or a gap shows where the near plane cuts the surface.** Early sign:
    WP15's crossing. The designed remedies are the meniscus's width, a lens test at each pixel's own point
    and [the lens cut](#under-water) of the sheet as it is drawn. The wrong fixes are a camera that is kept
    from touching the surface, and a second surface function tuned toward the drawn one.
24. **Deep water is black**, because the exposure is metered from the sky. Early sign: WP15's views at depth,
    which are built before the meter follows the light. [The meter](#light-under-water-caustics-shafts-and-the-meter),
    in WP16, is the remedy; the wrong fix is brightening the water's own light.
25. **The caustic field costs too much**: thirteen draws of a fine grid every frame. Early sign: WP16's
    record. The designed remedies are coarser grids for the deep rungs, rungs a factor of 2 apart, a smaller
    window, and a cadence below the frame's with the field carried between. The wrong fixes are one plane
    for every depth and a played texture.
26. **The net reads as a pattern laid on the bed and not as light**: too even, too sharp at depth, or
    crawling under reconstruction. Early sign: WP16's first captures. The blur by depth and the beam's share
    are the mechanism; the look is tuned against the inspected items, and three failed looks on one cue go
    to the log. On the hull and a sunk float three looks did not join the light into a net
    (27 November), and [WP27](#the-net-on-the-hull-and-a-sunk-float) takes the joined net. On the lake's and the sea's
    beds three more gave moving patches and no joined lines, and [WP27](#the-net-on-the-deeper-beds) takes
    that too.
27. **Shafts boil or band**, because the march is a few jittered steps. Early sign: WP16's stills and WP10's
    sequences. The designed remedies are more steps, each step's read of the field's mean, and a march
    resolution nearer the picture's. The wrong fix is a blur of the finished frame.
28. **The forward pass will not take another texture in Chrome.** Early sign: WP16's preparation against the
    capability record. The designed remedy is the level packed into a layer of the field's array.
29. **The picture pumps or steps as the lens crosses the surface**, because the light at the lens changes
    faster than a viewer's eye would. Early sign: WP16's crossing. The designed remedies are the mix by the
    lens's share and the adaptation share; the wrong fix is a gain taken from the picture.
30. **A device admits less anisotropy than 16.** The smooth belt then comes nearer the camera, where part Y's
    rule puts it for that anisotropy. Early sign: the capability record, and WP3's Chrome stills from 40 m up. The
    designed answer is more taps along the footprint's long side in the shader, counted against the record. The
    wrong fix is lowering the moments' variance, which makes the far sea shimmer.
31. **The swell's lines do not show before they break**, because a long, low swell is steep enough to see only
    in its last wavelength, after it has turned and closed up. Early sign: WP13's view from above shows one
    ridge at a time and the wind sea elsewhere. The remedy is the scene's and not the transform's: a swell
    short and tall enough to stand above the wind sea while it still bends, on a shelf wide enough to hold
    three ridges, seen from where their gaps can be compared
    ([the approach decision](LOG.md#wp13-approach-decision)). The wrong fixes are a live window, which is fed
    the same swell and draws the same approach, a second train of waves along the shore, and a turn or a
    height the transform does not give.

32. **The query in surf answers too late to use**, or holds the frame while it works. Early sign: WP13's
    paired record, which measured 18.9 s for one tick of eight floats in a gale's breakers; floats that
    fall back to the conformance model whenever they enter the surf; and answers that reach the game later
    than two ticks in the breakers while open water's arrive on time. A batch that waits for an admitted
    view is late whatever it costs, and [the tick stage](#bodies-and-the-query) removes that wait and
    nothing else. A batch is also late behind device work submitted ahead of it, on the one queue wgpu
    has, and no order of submission changes that: WP19's run from the sand measured it behind a 93 ms
    pass, and the remedy is that pass's cost ([risk 33](#risks)). The designed remedy for the cut's cost is
    [the coarse pass](#bodies-and-the-query), shared by a body's points; then a dispatch spread over nodes,
    ceilings taken at a cell's own depth after the depth limit, and component sums on a coarser lattice.
    The wrong fixes are a longer maximum age, a read of the field cache or of the camera's mesh, an answer
    that gives up the highest surface, a cut cell coarse enough to hide a lip, and a landing margin of one
    size, which drops the lip where the sheet bends most.
33. **The surf field cache holds the device across several ticks**, so every view with a beach in it is
    late and every query behind it. Delivery says when it is cheap enough, and no time for the view does
    (WP21.3). Early sign: WP13.12's record, 97 ms for the pass at the beach in a gale,
    which tripped the refresh-interval wire and was left; then WP19's control arm, 4% of open-water answers
    within two ticks from the sand. The designed remedies do each kind of work as often as it changes and
    leave the sheet as it is: the transform's table read once for each bed cell and stage a node's sheet
    reads, both presentations from one pass over the components, and no evaluation of a node that
    nothing in view reads
    ([WP21](#a-surf-view-a-running-game-can-afford-wp21)). Beyond them, each with the surf judged again by
    eye: narrower or coarser surf rings, a sum on a coarser lattice, a cache made on alternate frames. The
    wrong fixes are a smaller extent or a far camera, which do not shrink a pass counted in nodes, a lower
    rate of views, a reordered queue and a second path for the query past the view.
34. **A preset that changes the sea.** A level reaches something a query reads, such as the admitted bands or
    an interaction solve, and a float rides differently at Low. Early sign: WP36.1's equality test needs an
    exception. The remedy is to move that value back into the profile. The wrong fix is a tolerance.
35. **Low that is not the same water.** With mirror views, caustics and spray gone, a still lake at Low shows
    a blank sheet and reads as a different, broken feature. Early sign: WP36.3's fourth and fifth points.
    The remedy keeps a cheaper form of the look (the screen's trace, a coarse net) and not none.
36. **Speed work that never ends.** Each cut invites another, and the look drifts a little each time. The
    remedy is the three-trial stop and the comparison against WP36's recordings. The wrong fix is to thin
    Ultra or High until a number is met: the targets are aims, and a look that is too dear is a level.
37. **Rays that are too dear or too noisy on rough water.** One ray a pixel on a breeze-ruffled lake is noise,
    and more rays are milliseconds. Early sign: WP39's first paired record. It stays an Ultra level and the
    mirror views stay the default; that is the outcome the owner's "try them" allows.

## Proof and builder handoff

- **The bar.** The owner, 17 November 2026: "Ok let's lower the bar." Thrum is a game engine, and the aim is the
  most plausible result as fast as possible, not physical accuracy ([the owner's bar](../../../ORCHESTRATE.md#what-is-proved-and-how-hard)).
  For every work package not yet Done, water passes on its look, judged against the work package's inspection list at
  the bar of Sea of Thieves and the shipped games each work package names, and on its speed, as cost records.
  What a game reads stays tested: the map, the long waves and the body query against `thrum-water-model`, at a
  tolerance each test states, because a float must sit on the water that is drawn and answer the same on every
  device. So do the contracts: the frame contract's depth, motion and reactive coverage; state through pauses,
  hitches and a replaced device; no wave across dry ground; a capability left out costing nothing; and what one
  part hands another, each tested as a property of the frame and not against a light or wave model: the wake a query
  answers is the wake's state (WP6), a hitch is one step of the elapsed time for wake and foam (WP6, WP7), the
  exposure scale and each medium reach a gathered surface once (WP8, WP15, WP14), and the Sun's visibility
  under water is read at one place by the bed and the shafts, which darken the water over the bed's own
  shadow (WP16). How light,
  foam, wakes, caustics and shafts are computed is not held to an f64 reference, a closed form or a bound
  measured first. The equations in the sections above are the mechanism to build and a builder's diagnostic
  when a look is wrong; a builder may tune their constants by eye and records what changed. WP1, WP2, WP3 and WP12
  stand as they were proved.
- **Targets.** `mac-metal` on both recipes and `chrome-webgpu`. `ios-sim` is not a target. Chrome checks need a
  browser launch outside the Codex sandbox, granted per run; if one is refused, leave the item open and say so.
  Never substitute a Mac result.
- **Other targets.** Merges build for the Mac alone: after changing `examples/water/tests/`, run
  `bash scripts/check_cross_target.sh`.
- **Capture.** Inspected items use T2 engine capture in the mode they name, at 2560×1440 until the showcase's
  extent exists. An item gives the cue, the views and the range. The route, the framing and the length that show
  them are the builder's and the reviewer's to choose; frames are judged whole and at native size, and motion as
  consecutive frames at 1x. A crop is taken at the frame's own pixel size. An enlarged crop, a pixel reading or
  an instrumented shader may explain a defect seen that way, and a difference found only by one of them fails
  no line of an inspection, because a player does not see it. The example wires the tap as `examples/v1-game`
  does, under ruling 3 where the tap or the shell assumes the V1 game.
- **WP10 motion.** WATERS owns the depth, motion, reactive coverage and history validity it submits.
  Crossing the lens rejects changed-medium pixels and preserves global reconstruction history. Record a defect isolated to the reconstructor in the
  APPLE-PRESENTATION log. WATERS owns open-sea and lake crest shape, shelter, foam and distance filtering.
  WP20 owns the pitching beach breaker.
- **Cost records.** Each work package that adds frame work takes [the paired record](#cost-account) again, beside
  the last record for the same view. A tripped wire is investigated and written up there. It never ends a
  session `BLOCKED`. WP20 also has a named unloaded sitting for its 67% decision.
- **Looks.** Where a work package's inspected items judge a look that is tuned, the foam of WP7, the breaker
  section of WP13 and the net and shafts of WP16 among them, get a fresh opinion before review. After three looks
  that fail the same cue, record them in the log and end `BLOCKED`. WP26 reached that stop. Its resumption and WP27
  follow the [bounded decisions below](#light-under-water-that-wp16-left-wp26). WP20 reached that stop
  on the whole beach as well as the earlier width repair. Its [one remaining candidate](#breaking-surf-seen-from-the-beach-wp20)
  parks on the first failed whole-beach look on either target.
- **GPU.** Every GPU check holds the `gpu` lock. Scratch goes in `tmp/waters-<work-package>/`, selected evidence in
  `.orchestrate/evidence/WATERS/`.
- **Exact baselines.** Water adds crates and an example beside the existing scenes and moves no retained image.
  No work package runs the exact-image verifier as an item: the scheduled `exact-images` check on main and
  the reference guard in `./dev check` hold that ([the ruling](../ARCHITECTURE.md#proofs-run-once-on-main)).
- **Engine tests hold no game content.** `thrum-water` and `thrum-water-model` are tested on beds, bodies and
  pressure patches the tests make. The island, the craft and the channel are the example's.
- **Broadsides.** A resource, read at the commits in [what Broadsides offers](#what-broadsides-offers) and never
  changed. A builder may copy its code, shaders and assets as they are wherever they implement a mechanism of this
  design, and writes from this design and the published sources wherever they do not: the design decides, and a
  file is never a reason to change a mechanism. Every copied or translated file is listed in
  [the tracked provenance record](../../provenance/WATERS.md) with its source commit and path. The owner's words of 14 November cover
  what Broadsides' authors wrote. Material in Broadsides that came from elsewhere keeps its own licence, which is
  recorded with it, and none that is GPL or share-alike is copied. A copied kernel is held to this module's
  items like any other code. Scheduling, allocation and host glue are written for Thrum's seam.
- **Dependencies.** New crates and any third-party dependency are registered in `.config/architecture.toml`.
- **Maturity.** A ledger row for `E1.water` is added in WP2 and kept current, with implementation, correctness,
  visuals and device apart.

## Finishing WP15 after its diagnosis

WP15's work is merged on main, and four reviews failed it
([the diagnosis](LOG.md#wp15-diagnosis)). Seven of its nine items passed the last two reviews. The next
builder starts from main and proves all nine again, because WP15.3 changed.

- **What changed.** WP15.3 no longer asks for the bank inside the disc:
  [the window shows what the camera's own view holds](#under-water). The dive camera returns to 105° at every
  pitch on both lake stages, and the refracted ray's trace is sized for what a 105° view holds, not for a
  shore outside it.
- **What is left to repair.** The hull seen through the surface from beneath. Three reviews found it wrong
  in three ways: torn into bands under the waterline, shown where no optical ray meets it, and cut by strips
  of sky in the window, where a march sized for the far bank stepped over a hit 2 to 12 cm along the ray
  ([the last reading](../../../.orchestrate/evidence/WATERS/WP15-review/613abaf/hull-rays.txt)). Each repair
  met the review's one view. [The surface from beneath](#under-water) gives the one rule: the refracted ray
  finds a registered body across its box, as a reflected ray does above water. Check the hull in every view
  WP15.3 and WP15.5 name before review, on both targets, and not only the view the last review named.
- **What stays.** The lens cut, admission, the water between, the crossing, the frame contract and the cost
  record passed as they are. Change them only where the repair above needs it, and run their checks again
  if it does.

## Open questions

| Question | Settled by |
|---|---|
| What does the surface pass cost against the refresh interval, with the map and several bodies? | WP2 and WP4 record it; WP11 records it at the showcase extent on both recipes. Tuning is the later performance phase |
| Do the two endpoints of interaction waves and foam serve `EFFECT-GRAPH`'s cadence rules as built? | WP6; a failure is a proposal there |
| What do the gather and the rays cost where they fill the view? | WP8 records it |
| What tolerance does the map meet against the model on Metal and in Chrome? | WP4.1's test states it, small beside what a float or a waterline would show |
| Does a beach read as a beach with a swash and no surf, and its foam as carried by the uprush alone? | WP4 and WP7, for a profile without surf; [risks 12 and 17](#risks) |
| Does the breaker section read as a breaking wave from the sand, from above and from a kilometre off? | WP13; [risk 20](#risks) |
| What does the cut for the highest surface cost, in the model and in a tick with every float in the breakers? | WP12 and WP13 record it. It was 18.9 s a tick in the gale, and WP19 makes the cut coarse to fine and holds it to the query's age contract; the cut cell, the coarse cell, the margin floor and the bend factor are the knobs |
| What tolerance does the transformed field meet against the model on Metal and in Chrome, and what do the lags cost to prepare and to read? | WP12 records preparation; WP13.1's test states the tolerance, small beside a breaking wave's height |
| Can Thrum's renderer draw a second view of the scene, and at what cost? | `SCENE-VIEWS`' planning and its first work package; WP14 records the water's share |
| Does exposure need to know the camera is under water? | Yes: [the meter](#light-under-water-caustics-shafts-and-the-meter), in WP16 |
| What do the caustic field and the shafts cost, and how many rungs does the look need? | WP16 records it; [risk 25](#risks) |
| Why do the rays merge into a glow at WP26's two stations in the example's water, and what makes separate beams read there in a shipped game? | WP26.1's study; [beams in shallow water](#beams-in-shallow-water-wp26) |
| Why does the Sun's light on the hull and a sunk float not join into a net, as it does on the bed, and how does a shipped game make it read there? | WP26.6's study; [the net on the hull and a sunk float](#the-net-on-the-hull-and-a-sunk-float) |
| Which stage loses the joined lines on the lake's and the sea's beds, the field, the bed's Sun-path factor or the composited picture, and how does a shipped game make them read at those depths? | WP26.8's study; [the net on the deeper beds](#the-net-on-the-deeper-beds) |
| Why does the eye find no darker water beside the keel, where the march takes the hull's shadow out? | WP26.9's study; [dark water beside the keel](#dark-water-beside-the-keel) |
| What adaptation share reads right from the shallows to 20 m? | WP16.8; the example's 0.75 is a starting value |
| How does a river's reach answer a change of its source's stage? | `RIVERS`' planning; here the ends follow and the reach stays as prepared |
| How do basins that overflow into each other merge and part? | `PUDDLES`' planning, with this module |
| Does one mean current a window serve interaction waves in running water? | `RIVERS`' planning, on WP9's channel |
| Do long ripples at a run's mean speed, and a pattern sheared between runs, show on a solved river? | `RIVERS`, on its first solved reach; a remedy is a work package here ([carriage](#carriage-by-the-current)) |
| How many sampled textures does the surface need with the map, against sixteen? | WP4 counts against the record |
| Is an Apple-tile kernel variant a measured win? | WP11 |
| How far does each preset get toward the display's refresh and the 30 frames a second floor on this Mac? | WP36 records each preset; WP37 cuts and records again |
| Why do the portable recipe's present and tone-encode passes cost 13 ms with water drawn and 1.2 ms without? | WP37, before any other cut on that recipe |
| Which preset is this Mac's default? | The owner, from WP37's record; High until then |
| Does unsorted, once-lit particle spray read as thrown water beside foam, and as well as the crest spray pass it replaces? | WP38's and WP40's inspections; [the retirement rule](#thrown-water-spray-and-splashes-wp38) |
| What does a reflected ray cost beside the mirror views, and is it a win on any water? | WP39's record; the default stays the owner's |
| Does a flat-coloured hit off screen read beside the screen's colour on still water? | WP39's inspection; `RAY-TRACING`'s [risk 7](../RAY-TRACING/DESIGN.md#risks) names the remedies |

## Water fixtures and full sea sweeps (WP17)

For the basin oracle, shrink the bed
around the turning, lag and exposure witnesses. For the surf oracle, keep a genuine overhang and a
multihit column in each of the three geometries, with the independent fine forward reference at the
witnesses. For the water scene and GPU water tests, use a compact beach, basin or chart, a small target
and only the submissions needed to exercise wet and dry samples, tick-page ownership, visible contribution
and foam transport. Put force, shelter and settling logic that needs no GPU in CPU tests. Keep a device
witness for the query answers consumed by the float and the wave, shoreline and film data the device
produces.

Move both portable forward-cache sweeps whole to the long tier. At light and high wind, early and a day
in, they compare every base texel and every filtered mip at production dimensions. Direct base-block
averages expose addressing, edge-block and high/low carry failures across the full hierarchy. Those
portable faults are caught by the scheduled main-branch run after merges. Mark each named long test
with an ignore reason beginning with `long:`. List `thrum-sea::it` once in `.config/long-tests.txt`
(release with overflow checks) with the fault that would reach main before the long run catches it.
Raise the `main-tier` rule version as the settings require. Run these cases in that build on the branch,
then take the covering `long-tests` record on main. Verify that the normal runner skips the moved cases
and the long runner executes each once.

## Early-time native ambient comparison (WP28)

The native early-time case reads one submitted production sea frame and compares it against the
independent f64 model. It checks 4,096 world queries, every texel of eight 128 × 128 long-wave cache
levels and 1,024 samples in each of three spectral cascades at 19 + 0.375/60 seconds in a 20 m/s wind.
A sampled cache can miss a displacement or slope error confined to one texel of one level.

Run this case whole in the scheduled long tier, through the existing `thrum-sea it release` entry.
Document the deferred early-time native fault beside that entry. WP28 authorises one additional
`long:` test and the corresponding version and baseline update for the `main-tier` rule.
The native day-in and portable cases retain their current selections.

## Compact Metal craft trail (WP18)

The trail test drives the wake scene through 692 submissions at a 60 Hz simulation tick to read five
samples of the submitted film stocks. Its witness is the stock left by the same 6 m/s craft on a real
Metal device after the source is removed, through 60.1 seconds of simulated time. The 32 × 24
target and 50 ms test-only tick on `build/waters` reduced the run to 182 submissions within the
foam catch-up limit and measured 1.827 s alone. Keep the five elapsed checkpoints and the existing
cover, width, peak and final fade bounds.
Keep this guard in the fast tier.

## A surf query a running game can use (WP19)

WP13 merges the cut as [the whole cut](#bodies-and-the-query): right, and 18.9 s a tick with the example's
eight floats in a gale's breakers. WP19 makes it [coarse to fine](#bodies-and-the-query) in
`thrum-water-model` and in the dispatch, and shows the age contract with the game running. It changes what
the query costs and nothing the query answers, the surface draws or the foam reads. Start from the cut WP13
merged. [Part AA](../../../.orchestrate/evidence/WATERS/WP19/query-reach-study.md) and
[part AB](../../../.orchestrate/evidence/WATERS/WP19/coarse-rule-study.md) have the figures and the source
that produced them. The coarse cell, the margin floor and the bend factor are starting values, and WP19.1
holds whatever they become. WP13 keeps the regular-wave run-up and draw-back and the highest-surface query.

- **The model first.** The two passes go into the model's cut, and the whole cut stays in its tests as the
  reference. The reference is the whole cut as a game reads it today: its highest triangle
  [refined](#bodies-and-the-query) on the sheet, or left at its interpolated height where the refinement
  does not converge. The two passes change which nodes are evaluated and nothing after the highest triangle
  is found, so the public answers are compared, and the triangle alone is not the expected height: on the
  shoaling production sheet at (−25.072, −7.435) m it is 0.4436 m and the refined answer 0.4548 m. The
  many-train sheet is the test's own: 64 long components or more over a beach it makes, steep enough to
  throw a crest further than 5 m, since a sea of many trains is where the ceiling and the throw part
  furthest. Seed its columns under lips as well as at random: in part AA one random column in a hundred
  held three surfaces. One lattice evaluated once serves the whole cut of every column, which keeps the
  test in the fast tier.
- **The island's gale** is compared in the water scene's own CPU tests, since the island's bed is the
  scene's. Its columns are the design review's, at 2.0 s and world
  (x, z) = (−142.17685937352712, 8.880178254307927) m, and columns **under a fold**: each at the centre of a
  cut-cell triangle that the throw has turned over, so that it holds three surfaces or more. Take them near
  one another, where one lattice over their reaches is the whole cut of each: about 600,000 nodes, half a
  minute on one core and a few seconds across the Mac's, which keeps this test in the fast tier too. With
  the bend factor at 0 the review's column answers 1.9 m low. If WP13 has changed the gale and that column
  no longer tells the two rules apart, find one that does as part AB's source does and add it.
- **The dispatch.** A body's points share the coarse pass. How nodes are laid out, stored and spread over
  the GPU is the builder's. The tick still has one batch for every posted point, which is what WP5.1's
  count of dispatches guards: the cut's passes are part of that batch, and if they are dispatches of their
  own the count keeps its meaning, one batch a tick whatever the number of bodies. The storage the passes
  add is counted against the capability record, and a profile without surf still creates none of it
  (WP13.2).
- **The running run.** `water_cost.py running --scene surf` takes two arms on the island in a gale: the eight
  floats held in the breakers, and the same floats held in open water beyond every throw reach, which is
  the control. Both arms are drawn from the island's sand camera, where a player in the surf stands and
  the surf's rings lie over the bed, and a station takes its answer as the island's floats do, from what
  the tick's drain hands over (the WP19 review's findings 1 and 2). The floats are held in place by the
  run, so they stay where the cut is made. An answer's lateness is counted in ticks, from the tick that
  posted its point to the tick whose drain first handed it to the game. A use of
  [a held answer](#a-surf-view-a-running-game-can-afford-wp21) is counted apart, as neither a delivery
  nor a fallback. The control shows what the machine delivers with no cut in the batch: draw at an extent at
  which nine of its answers in ten arrive within two ticks under the machine's ordinary load, and say
  which. The breakers arm must then do the same, at the same extent. A frame that outlasts two ticks with
  no water in it is a hitch, and the tenth is for hitches; all 48 stations arriving seven ticks late on
  every tick is not one, though each is inside the maximum age, and the run fails it. The run also fails
  on an answer older than the maximum age, a fallback or a blocking read, in either arm. If the control
  itself delivers fewer than nine in ten, the run measured the machine and not the query and does not
  pass: take it again, at a smaller extent if need be, and do not ask for a quiet machine. The record
  keeps the lateness of both arms, and the breakers arriving later than open water, inside the nine in
  ten, is a tripped wire to investigate.
- **The tick stage.** WP19's first candidate, `3110457e6` on `build/waters`, has the two passes in the model
  and the dispatch and builder passes for WP19.1, WP19.2 and WP19.4. Its running run failed in both arms,
  the control included, because the batch rode the frame
  ([handoff](../../../.orchestrate/evidence/WATERS/WP19-handoff.md)). Once `EFFECT-GRAPH:WP6` is Done the
  batch moves to [the tick stage](#bodies-and-the-query): its inputs, its dispatch, its copy and the start
  of its map, with the one batch a tick that WP5.1 counts. The run's skipped opportunities are then
  advances that reach the device with no view submitted, as a window's are. `advance_without_rendering` is
  the advance of a host that has lost its device, and no batch is submitted in it. The stage removes the
  wait for a view and no device time: an answer is late by what is left of the frames submitted ahead of
  it, plus the batch's own. That record's breakers arm completed a frame every 72 ms against 20 ms in open
  water, so the cut's device time is still to come down, by [risk 32](#risks)'s remedies. The cost record's
  query time is the tick pass's, read under its name from the same timing feed.
- **Carry and state on the stage.** The move changes two things an answer shows, and WP19.5 and WP19.6
  hold them on Metal with the host's views scripted. The source of the cascades is one view older than
  when the batch rode the frame, so [the carry bound](#bodies-and-the-query) is five ticks: an ordinary
  post, four ticks ahead of its source, keeps its cascade support, and a source more than five behind
  loses it. And a post is answered only from [its own world's state](#bodies-and-the-query). WP5.1's
  gale test posts before the first water view, discards that view and reads supported cascades from the
  first view submitted. On the stage both askings come before that view and find no state, so the post
  waits with no batch made, and the test's cascade comparison moves to a post answered after the view has
  seeded the state. The posts and the drains take their endpoint from the fixed update, as `EFFECT-GRAPH`
  WP6 hands it. WP19.6's restore drains on the new endpoint before it posts, as the island does, with a
  former result one tick old whose body is still live, and that drain must hand over nothing: a mailbox
  that drops the former timeline's results only when the new one posts has already moved the float by
  the old wake.
  The running run submits a view before its first measured post, as its first record did, so its count of
  fallbacks starts on a seeded timeline.
- **The cost record** is taken again as WP13.12's was, beside it.
- **After WP21.** WP19's second candidate, `ab950b5b9` on `build/waters`, failed the run from the sand in
  its control arm, and neither the cut nor the stage was the cause. The surf field cache held the device
  for 93 ms of every view, and a tick whose drain brought no result sent a float to the fallback.
  [WP21](#a-surf-view-a-running-game-can-afford-wp21) settles both and proves the control arm by itself.
  WP19 then takes the pair and the cost record again, as its items stand. A control still under nine in
  ten is not read as a view holding the device: a cheap view can sit ahead of a late drain. The run's
  record says [where each late answer waited](#where-a-late-answer-waited), before submission, between
  submission and publication or after publication, for both arms. A wait between submission and
  publication has no cause until evidence tells device work from the host's polling, and that section
  says what the evidence is and where each repair goes: a pass of the water's is brought down here as
  WP21 brought the cache down, a fault in the mailbox's drain is repaired here, and WP19 ends `BLOCKED`
  on the stage's bound, on another module's pass or polling, or on a cause still unresolved.

## Breaking surf seen from the beach (WP20)

From the gale handoff camera, three nearby white marks appear to sit on flat water. The brightest ends
in a hook. Inshore, similar-sized white blotches cover the shallows even between fronts. The three changes
to the foam width moved the abrupt end between 13.16255 s and 3.263 s or thinned the trade-wind wave to a
hairline. The same-submission diagnoses explain those pixels. The full frame calls for a different unit
of work, the passage of one breaker from swell to spent wash.
[Reviewed frame](../../../.orchestrate/evidence/WATERS/WP20-review/30c260f/gale-shoulder.jpg) ·
[Builder handoff](../../../.orchestrate/evidence/WATERS/WP20-handoff.md).

**What earns geometry, and what earns history.** Guerrilla used one hand-animated breaker cross-section
in *Horizon Forbidden West*. A small displacement texture supplies the forward and upward motion. A
different animation phase along each curved wavefront lets one shoulder stand while the next section
plunges. Guerrilla reports visible foam popping at insufficient triangle density and describes raising
tessellation locally. In *2XKO*, Riot gets a barrel at Scuttler’s Strand with procedural 3D vertex
displacement. Even its stylised stage gives the inside of the lip a silhouette that survives a change
in colour. These are two ways to author a fold that can be evaluated cheaply at selected vertices.
[Guerrilla, SIGGRAPH 2022, slides on cross-section deformation and triangle density](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf) ·
[Riot, Rolling Shore Waves in 2XKO](https://forums.unrealengine.com/t/talks-and-demos-rolling-shore-waves-in-2xkos-scuttlers-strand/2705287).

At the beach in *The Last of Us Part II*, Ikeda projects a baked curl, churn and foam into existing
ocean buffers. Kazamaki describes carrying the effect onto the sand with foam projections and a wet
sand material through run-up, drainage and seepage. The visual reference is the player’s ability to
follow whitewater from the impact through that reversal. [Ikeda, Curl Wave at Beach](https://media.gdcvault.com/GDC%2B2021/GDC21_Creative%2Band%2BExperimental%2BVFX%2Bin%2BThe%2BLast%2Bof%2BUs%2BPart%2BII.pdf) ·
[Kazamaki, Beach Waves](https://quinnkay.artstation.com/projects/ELLvPK).

Two published results inform the choice. Thürey et al. attach sheets to active breaking segments
and generate foam where a sheet lands. This localises both the expensive geometry and its source
of whitewater. Zhang et al. (2026) preserve a nearshore displacement profile at full weight across
the curl and blend at its margins. Their GPU timings are for their own UE scene on an RTX 4060 Ti.
For Thrum, sweep one shared parametric section along a traced crest, keep the fold at full strength
in its resolved interior, and use its moving impact footprint to deposit the wash. This gives the
frame and game query the same surface and gives foam a history after the strip leaves the beach.
[Thürey et al., Real-time Breaking Waves for Shallow Water Simulations](https://matthias-research.github.io/pages/publications/breakingWaves.pdf) ·
[Zhang et al., nearshore displacement and transition weights, §§2.2–3](https://www.mdpi.com/2220-9964/15/12/522).

**Where the line comes from.** Trace a crest of the incoming, refracted long swell through neighbouring
shore transects at a common unwrapped phase. Interpolate the cross-shore position between samples of
the same arrival. End the connected span at land, a phase singularity or where exposure and swell die.
Successive crests follow the wind, tide and bed. Over this span the local depth and incoming envelope
advance the breaker section from rising shoulder through pitch to collapse. Work along the crest in
metres, so the shoulder, face and trailing whitewater all lose strength toward the same physical end.
The wet ridge continues through places where only part of it has broken. This gives the beach long
rolling lines with natural gaps between sets and a visible shoulder where the white ends.

**Where the height comes from.** In a narrow strip about that curve, sample the water sheet along
and across the front, including the trough, steep face, forward-thrown lip, underside and back.
At the late gale witness, adjacent sections at breaking indices 2.74–3.99 already had zero throw
in the island profile. Change its shared table so those passing sections progress from shoulder
through overhang to impact before the bore flattens into the swash. Preserve the accepted close
pitch and single wet edge. The dense 1 m trial shows the relief available at this witness, and its
23.50 ms median tick surf-cache pass under shared load puts whole-ring refinement out of scope.
[Matched section and mesh trials](../../../.orchestrate/evidence/WATERS/WP20/connected-front/strip-feasibility/README.md).

Generate connected rows of vertices in material coordinates along the visible crest, with cross-shore
vertices at the turns of the profile so triangles describe the underside. Replace the covered faces
of the ordinary rings in that footprint. The strip perimeter meets their common edges on the same
sheet, with full throw inside and the ordinary mesh spacing at the seam. Shade the curved water
face from its surface normal, with fresh whitewater
travelling over the lip and down into the bore. From beach level the lip occludes water behind it. From
above, lit shoulder, turning face and lower turbulent bore give the wave relief before it turns white.
This removes the soft bar and hook even at the handoff, where the old lattice supplied colour alone.
Coarsen by projected size, keeping the raised ridge while it spans pixels and filtering the subpixel
fold into the same wave's coverage at the 1 km view. Match ends, position and timing through the blend.

The curve and strip sample the [forward sheet](#surf-the-shore-transform-and-the-breaker). If the
crest shape itself must change, change its shared section in the model and WGSL together. The game
query reads the highest branch, the frame writes the nearest visible one and its motion comes from
the previous presentation of the same material point. Keep the single wet edge, the sheltered lee
and the calm control. This uses the agreed wave-theory surf, within WATERS, without a fluid bake or spray.

**Where the foam goes.** Use the breaking part of the curve to sweep a finite area of fresh film across
the falling face and bore on each tick. Join adjacent impact points from the previous and current
tick into swept quadrilaterals. Their shared ends and taper give a single patch with finite width.
Rasterise their wet area into the film stocks, with each event's weights normalised at each resolution
before saturation and ageing. Feed submerged air under the lip. Redistribute the existing
wet lost-power budget over the swept footprint, conserving its integral and retaining the weak wash
from unresolved waves. The bore spreads a patch shoreward. Across the swash band use the sheet's
signed thickness-change rate to find the cross-shore speed of its equal-thickness line. On the rise
keep the bounded uprush. On the fall, carry wet film seaward at a fraction of the retreat speed,
with the same speed cap. At the shallow margin this sets the cross-shore drift even in an onshore
wind. Blend back to the ambient drift at the seaward limit of the swash. The retreating edge overtakes
the slower film and exposes part of the patch. That lace stays at its bed position and fades until
rewetted, while the part still afloat opens into holes and travels back with the draining sheet.
Younger dense sheets, older remnants and open water between sets give different scales and densities at neighbouring
points of equal depth. Fine bubble detail only modulates the cover that arrived there.

For WP20.1, name one arrival by its unwrapped crest phase, adjacent transects and engine ticks.
Record its booked and deposited film plus air separately on the fine, coarse and bed-aligned grids
over the same world footprint. They are three estimates of one event. Check the cut and edge blend
against that event. In the ordinary motion, mark a beach landmark and the times of impact, furthest
run-up and retreat in the receipt so the reviewer can find the same patch unaided. Inspect the
background between arrivals separately for persistent, evenly spaced flecks.

Carry that broad cover beyond the camera-following foam windows on a coarse, bed-aligned grid of the
prepared surf shore. Keep only cells in the reachable break and swash band across the body's stages.
Step the same birth, drift and ageing rules there on ticks. When either camera window moves, keep the
stock in its overlap. Before a newly covered shore cell contributes to a draw, initialise its film and air
from the bed-aligned stock at the same world position and tick endpoint. That sample already includes the
endpoint's births and ageing. Advance it locally from the following tick. Blend the estimates with weights
summing to one through the window edge. Even a cut that places the fine window's centre over a spent
breaker shows the aged patch on the first beach frame. This replaces
the distributed steady-state shore estimate that could cover the whole beach in similar white marks.
Open-water whitecaps retain their estimator.

**Work and cost.** Evaluate coarse fronts on the prepared shore band each tick, including off-camera
cells that hold the foam history. Refine only the visible shore length at the projected section detail.
Bound coarse history by prepared shore cells and births by the cells swept in a tick. Share the front
evaluation between geometry and deposition. Cull geometry outside the view, interpolate on repeat frames and
allocate the shore work only for its enabled capabilities. Account for active cells, vertices, bytes
and named GPU passes in the gale. Size the strip buffer from the maximum visible spans and rows
the recipe admits. When demand exceeds it, coarsen the least projected spans first. Carry the
front attributes on the strip so the water shader can drop the neighbour search there.

**One candidate, one visual decision.** Resume the unmerged work at `b8e28e789768`. Start at the
gale handoff with the shared profile and local mesh together. Compare foam-hidden fixed frames at
3.263 s and 13.16255 s with the matched trials to isolate relief. Build the swept wash into that
same candidate. For the decision, play the ordinary uncropped T2 realtime takes at 1× on portable
Metal and hardware Chrome, each from its own advancing submissions. Judge the whole beach first,
then inspect WP20.2–3’s matched witnesses and controls. The close fold, a foam-hidden still or a
stock readback alone cannot pass the look. If the builder, fresh look or reviewer rejects the whole
beach on either target, **park WP20 on that first rejection**. Record the revision, target, time
and visible failure in the handoff, leave the items open and stop before timing or another renderer pass.

WP20's named unloaded sitting follows visual acceptance on both targets. Build both revisions before the lead's quiet
window. Take the timings once competing builds, GPU runs and captures have drained. On M3 Max use
portable Metal, capture off, 2316×1497 actual internal and output extent
(67% of 3456×2234 in each dimension), with the ordinary water settings and reconstruction off. Pair
the reviewed renderer (`07792832b` with the handoff’s timing-driver patch) and the visually accepted
candidate at the gale handoff and 2 m seaward gale stations. Warm the runs,
alternate baseline/candidate/candidate/baseline over matched engine times and separate tick and repeat
frames. Record CPU submission time, whole GPU frame span, the surf, surface and foam passes, per-arm
medians and p95s, plus surf-disabled and water-absent controls. Record other jobs and CPU/GPU activity
through the batches. A shared-load run or a GPU lock alone cannot establish the unloaded cost.
The extent and direct-render settings follow the [earlier WATERS 67% setup](../../../.orchestrate/evidence/WATERS/WP26/volume-candidate/cost-67/README.md).

Compare the whole-frame cost directly with **8.33 ms for 120 Hz**. An over-budget result needs the
absolute miss and its attribution, including any miss already present in the controls. A repeatable
surf-induced overrun rules out the candidate. Keep the 67% floor and report the failing station,
frame kind and pass to the lead. If a pre-existing overrun persists, the record must show whether
the revision reduces, preserves or worsens it and return the unmet full-frame target to the lead. Parity above budget cannot
pass the 120 Hz bar. Repeat a noisy pair in the quiet window before deciding. Submitted timings
measure rendering cost. Presented cadence has its own sitting in WP11.

## A surf view a running game can afford (WP21)

WP19's run from the island's sand camera failed in its control arm: 4% of open-water answers arrived
within two ticks, where the same query drawn from 2.65 km offshore delivered every one. No cut was in that
batch. The view was ahead of it. [The paired record](../../../.orchestrate/evidence/WATERS/WP19/review-fix-surf-cost.json)
at 2560 × 1440 has the surf field cache at 93 ms a frame, and WP13.12's had it at 97 ms. A view completed
in 123 ms with surf, 22 ms with surf disabled and 7 ms with no water. At 192 × 108 and at 96 × 54 a view
still completed in 113 ms and 118 ms
([the runs from the sand](../../../.orchestrate/evidence/WATERS/WP19-handoff.md)), because the pass's
work is counted in mesh nodes and not in pixels.

**Whose it is.** `WATERS`'. [The tick stage](../EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6) gives what it
says it gives: a tick submission goes ahead of its own view and behind whatever was submitted before it, on
the one queue wgpu has on Metal and in WebGPU. A view that holds the device for seven ticks delays every
batch behind it by up to seven, in any order of submission, and a second queue would not stop a dispatch
that is already running. So the stage is not reopened and no second path for the query is built. The
remedy is the device time ahead of the batch, and from the sand 93 ms of every view's is this pass. No
time for a view is the bar. How long a batch can wait behind a view and still be drained within two ticks
depends on when views are submitted and when the game drains: a 20 ms view submitted every other tick
leaves a 0.25 ms batch inside its two, and a cheap view does not save a result published after its drain.
The bar is delivery, which WP21.3 counts. The pass tripped the refresh-interval wire in every surf record from
WP13's first, at 22 ms, to WP19.4's, and each record answered with a sentence the tool writes for every
record in place of [an investigation](#cost-account). Under [the performance policy](../../design/AI-PERFORMANCE.md#performance-investment-from-the-first-design)
a confirmed cause is fixed while building goes on, and this one also breaks a contract.

**Where the work is.** The pass runs once for every node of the surface mesh and of the distant shore's
lattice, about 550,000 samples on the island. For a node on the bed it evaluates the forward sheet at this
presentation and at the previous one, again at the contour for a node in the swash, and four times more at
a ring's edge. Each evaluation sums every long component, 64 in the island's gale, and each component
reads its own lag and exposure from the shore transform's textures: 12 texels where the stage is on a
sample and 24 between two, more beside a cell's edge. That is 1,500 to 3,000 texel reads a node and of the
order of a billion a frame. [The cost account](#cost-account) planned "a few reads for each direction and
wavelength in use": the transform in one bed cell at one stage is 8 directions by 6 wavelengths, 56
texels at the cell's four corners, however many components read it. These counts are read from the source and the record's `shore_reads`;
which of them holds the time is to be measured. Three things are done more often than they change:

1. **The table is read for every component and every evaluation.** What the sheet takes from the shore
   transform depends on the bed cell it is read in and on the stage. It does not depend on the time, nor
   on the component beyond its direction and wavelength. So a read is shared by **place, footprint and
   stage**: every component, evaluation and presentation that reads the same bed cell at the same stage
   shares one read of that cell's table. That is not one table a node. The sheet at a node reads more
   than its rest cell, and each of these is a read of its own, made where the sheet makes it today:
   - *the contour.* A node in the swash takes the arriving phase from a sum at the still-water contour,
     which can lie in another bed cell. It reads that cell's table, and its own for the rest;
   - *a cell's edge.* Within a hundredth of a cell of a boundary the wave's direction is taken from the
     lag just across it, so the node reads those lags in the neighbouring cell as well;
   - *a ring's edge.* A node on a ring's outer edge is the blend of the sheet at its two coarser nodes
     (below), each with its own cell, contour and edge reads;
   - *a moved stage.* The previous presentation reads the table at its own stage where the stage has
     moved, and shares this presentation's where it has not;
   - *the distant shore's lattice.* A lattice node in view is one sum of the sheet, for this
     presentation alone, with the reads that sum makes.

   Reads that fall on the same cell and stage, from any of these, may be shared. The rest cell's table
   used in place of the contour's or the neighbour's is not a saving: it changes the arriving wave and
   its direction at the waterline and at a cell's edge, where the swash is drawn.
2. **The two presentations share nothing.** They differ by each component's phase, `ω·Δt`, and by the
   stage while a tide moves. Where the stage has not moved, one pass over the components at a place gives
   both sums there.
3. **Nodes that nothing reads are evaluated.** The cache is read by the surface draw, where a vertex reads
   its own node and four neighbours, and by the distant shore face. A node that no triangle in view uses,
   with the furthest the sheet can move a vertex allowed for, need not be evaluated in that frame. The
   distant shore's lattice is already culled so, to the nodes a pixel in view reads, and is culled no
   further.

**The order.** Measure first. With the pass's table reads switched off, then its components halved, then
its nodes halved, say where the 93 ms is, and take first the remedy the measurement names. The three
above are the designed ones, and each leaves the sheet as it is. How the table is held between its read
and the sum, how nodes are chosen and how the dispatch is laid out are the builder's, inside Chrome's
limits as on Metal.

**What does not change.** The pass writes two products, and each holds what WP13's pass put there.

- **The mesh's nodes.** An interior node holds the model's forward sheet at its rest place, as WP13.1
  holds it. A node on a ring's outer edge holds the blend that joins the ring to the coarser one outside
  it, as `fill_surf_cache` makes it today. Take the node's place in units of twice the ring's spacing.
  Round it down on both axes for one coarser node and up on both for the other. The node's displacement
  is the model's displacement at those two rest places, mixed by the larger of the two fractional parts:
  half and half between two coarser nodes, and the sheet's own displacement where the node stands on
  one. That is so at both presentations. It is not the model's sheet at the node's own rest place.
  On a 32 m crest of 0.5 m
  amplitude the mean of the heights 4 m to either side lies 0.146 m under the crest, ten times
  WP13.1's tolerance of 0.015 m, which is why WP13.1's guard leaves those nodes out. WP21.1 compares
  them with the blend of the model.
- **The distant shore's lattice.** Beyond the near window a node in view holds the phase and the
  strength of the breaking front at its place, from the same forward sheet, and zero where nothing
  breaks or the place is dry. The surface draws the white front seen from offshore from it, blended in
  between 80 m and 140 m from the camera. This is the surf line WP13 passed at 1 km. An empty or stale
  lattice saves work and moves no mesh node, no depth and no motion, so no check of the mesh shows it,
  and in Chrome the surf case reads mesh nodes alone. WP21.6 holds it by eye on both targets.

The mesh, its rings and their spacing, the lattice, the number of components, the section, the foam and
the query, which reads no cache, stay as WP13 and WP19 left them. So the surf WP13 passed is the surf
drawn. WP13's inspection is not taken again whole. WP21.6 takes the one part of it no check reads: the
front from 1 km and across the foam handoff, beside the draw as it was before the pass changed. WP21.1
holds the sheet in the frames where a saving could show: the first frame after the camera has turned to
nodes that were not being evaluated, after it has moved, after the stage has moved and after the
spectrum has changed. WP13.1's guard keeps its 4,096 points and its tolerance, from a view that holds
them. Drawn bytes that move because sums are made in another order are a deliberate change, refreshed
under [the baseline rules](../ARCHITECTURE.md#exact-baselines).

**What is not a remedy here.** A smaller extent or a camera offshore: the pass does not shrink with the
extent, and the sand is where a player stands. A lower rate of views, a reordered queue or a longer
maximum age: the batch is behind the view however they are arranged. And [risk 33](#risks)'s three that
change the drawn sheet: other rings, a sum on a coarser lattice, a cache made on alternate frames. Those
may come with the performance phase, each with the surf judged again by eye.

<a id="where-a-late-answer-waited"></a>
**Where a late answer waited.** Delivery decides WP21.3, so a run that falls short has to say where its
late answers waited, and the run's record does. For each tick's batch it has the tick of the post, the
tick the batch was submitted or the refusal that held it back, the tick in which the result was
published to the mailbox, and the tick whose drain first handed it over. Those four ticks put a late
answer in one of three intervals, and the record counts the late stations in each. They name a cause
for the first and the last, and not for the middle one:

- **before submission**, when its batch was submitted after its post's tick: the host made no asking, or
  refused the batch at its bound on outstanding tick submissions, and the record says which;
- **between submission and publication**, when its batch was submitted on its tick and its result was
  published after the drain two ticks on, or never. The record gives the interval in ticks and names no
  cause, because it holds two things these ticks cannot tell apart. A result is published when its
  map's callback runs, inside a poll of the host
  ([the tick stage](../EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6), rule 4), and the GPU may finish
  before the next poll. So device work that finished just after the drain, and device work that
  finished in the post's tick and waited for a poll or a callback, leave the same four ticks. A view's
  completion time is read at a poll too and does not settle it;
- **after publication**, when its result was published in time and the game took it late, or the
  mailbox handed over another in its place: a fault in the drain.

The two-tick verdict needs no cause, and a passing run looks for none. A run that falls short with late
answers in the middle interval leaves the cause **unresolved** until evidence tells device work from
the host's polling: the times the device itself gives its passes, which the cost record's timing feed
reads, beside the times at which the host was polled. Passes whose device time fills the interval name
a pass. A device that had finished, with no poll or callback until after the drain, names the caller
that polls, which in the running run is the run's own driver. The builder takes that evidence before
changing a pass, and changes nothing on the interval alone.

A repair goes to an owner the evidence names. A pass of the water's is brought down here, the cache
first. A fault in the mailbox's drain or in the run's own polling is repaired here. Where the designed
remedies are spent and a pass of the water's still holds answers past two ticks, write the split in
the log and end `BLOCKED`, and a planner adds the inspection a change to the drawn sheet needs. Where
the evidence names the stage's bound, a pass another module owns or a host's polling another module
owns, end `BLOCKED` naming it, with its counts. Where the evidence cannot be had or does not tell the
two apart, end `BLOCKED` with the interval's counts and its cause unresolved, and name no owner. A run
is taken again at a smaller extent only where device times show the extent's passes, and not the
water's, ahead of the late answers.

**The held answer.** The WP19 review found a second thing that fails WP19.3 with the view cheap. Its run
with views offered at the full refresh delivered more than nine answers in ten within two ticks, and still
left 528 open-water station uses, 11 ticks in 600, with no result in that tick's drain. The mailbox hands
a result over once, and the island sends a station with none to the conformance model. So one hitch, which
the tenth is for, drops every float for a tick to a surface that is not the one drawn, and no run under
the machine's ordinary load shows none. That is not [the contract](#bodies-and-the-query), under which a
result is unavailable when it is older than the declared maximum and a hitch ages answers. The mailbox
keeps it:

- **Once a tick, and only in a tick that gave the body nothing.** A drain hands a live body the newest
  result already delivered for it again when two things hold: the drain has no undelivered result the
  body can use, and no drain of that tick has handed the body anything, new or held. Each height is
  carried from its use tick to the drained tick by its rate of change, as a late answer's is, once and
  never on top of an earlier carry, and wet or dry is decided again from the carried height. The reply
  says it is a held one, so the island and the running run count it apart from a delivery.
- **A drain of a tick that has already handed the body something.** What it hands turns on one thing:
  whether the mailbox has an undelivered result the body can use. When that was published does not
  matter. New results are handed by the rules they have today, which the held answer does not change:
  a drain hands a body one undelivered result at most, and another the body can use waits for the
  next drain, of the same tick or a later one.
  - **One waits.** The drain hands it, as a first delivery at its own age, and its count rises. It may
    have been published since the earlier drain: WP19.6's guard drains tick 4, publishes a result and
    takes it at a second drain of tick 4. Or it may have been in the mailbox all along, behind the
    result the earlier drain handed: in `chart_queries_keep_both_tick_pages_and_sample_their_own_stage`
    the posts of ticks 7 and 8 are both published before the first drain of tick 9, which hands the
    tick-7 result and leaves the tick-8 one, and a second drain of tick 9 would hand that one at age
    one. The test takes it at tick 10, at age two. Both stand as written.
  - **None waits.** The drain hands nothing for the body and changes no count, whether the earlier
    drain handed a new result or a held one. It never hands the held answer a second time in a tick.
    WP5.1's guard drains a tick-3 post at tick 5, drains tick 5 again and gets nothing, and it stands
    as written. That result is the held answer at the first drain of tick 6, if nothing newer can be
    used then.
- **One existing assertion changes.** WP19.6's guard ends by draining tick 8, one tick after the
  restored timeline's first answer, and expects nothing. Under this rule that drain hands the tick-7
  answer again, held: the new endpoint's, with a calm wake. The guard's claim there is that neither
  result of the old timeline is ever handed over, and the builder keeps it by asserting whose answer
  the drain hands. Any other test that expects an empty drain one tick after a delivery is brought to
  the rule the same way, with its claim kept.
- **To the maximum age.** When the held result's post is more than the maximum age behind the drained
  tick, the mailbox lets it go and the drain hands nothing for the body. No count of the mailbox's
  changes, because the result was counted when it was first delivered. The float falls back, and the
  game counts that use unavailable as it counts any station without an answer.
- A newer result takes the held one's place when it is first delivered, at its own age.
- **Its own water's.** A held result is its world's, its body's and its device's. A drain on another
  world epoch or timeline hands it to no one, as [the former timeline](#bodies-and-the-query)'s results
  are dropped, and a changed generation ends it. So does the readback reset, which the water's rebuild
  makes when a device is replaced or the profile or the bodies change, and which already drops the
  results published and not yet drained. A rebuild resets the wake to calm, and the answer held from
  before it has the old wake in its height. World, generation and age can all still pass at that
  moment, so none of them is the test. The first drain after the reset hands nothing for the body, and
  the float is on the fallback until a result made after the rebuild is delivered. This is
  [the tick stage's rule](../EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6) that a result belongs to the
  device generation that recorded it, kept where the game takes the result.
- The age counts take each result at its first delivery, so the share within two ticks still measures
  delivery, and uses of a held result are counted apart.

The game does not change: the island takes what its drain gives it, and a predicted column more than 2 m
from the station still sends that station to the fallback.

**The proofs.** WP21.2 holds the held answer and the repeated drain on the CPU, with results the test
publishes, since the rules are the mailbox's own and need no device. Its repeated drains include one
with two results published before the tick's first drain, which a test that starts every repeat with
one result does not reach. It runs the two Metal guards that drain a tick twice beside it: WP5.1's
unchanged, and WP19.6's with its last drain's assertion as above. WP21.3 is
WP19.3's control arm taken by itself from the sand, `water_cost.py running --scene surf --arm open-water`,
at the extent WP19.3 will draw. It is decided by delivery and by nothing timed: of every station posted,
nine in ten first handed over within two ticks, a station never handed over counting as late, and no
station sent to the conformance model. Its record is the one
[where a late answer waited](#where-a-late-answer-waited) reads, with its late stations counted by
interval and no cause named for a wait between submission and publication. Its corrected driver is on
`build/waters` at `ab950b5b9` and merges with this work package. WP21.4 takes the paired record again at WP13.12's view,
with the cache's time beside WP13.12's and WP19's, the nodes evaluated beside the nodes held, the table
reads of each kind above counted as the pass makes them, and the measurements of **the order** above as
the cache's investigation. No figure in it decides the item: WP21.3 is what the cost has to buy. WP21.5
runs WP13.10's Chrome case on the changed pass. WP21.6 is the distant front by eye. Its reference is the
draw before the pass changed: `fixed` stills from the revision the work package starts from, at WP13.7's
1 km view and its handoff view, taken before the pass is touched, then the same stills from the result,
on Metal and in Chrome. The breakers arm, and the pair, stay WP19's.

## A small Metal cut check (WP25)

`many_component_metal_cut_matches_the_model_with_grouped_or_single_stations` is WP19.2's guard: only a
device runs the dispatch's shared nodes and its WGSL cut. Alone on 26 November 2026 its process used 3.3 s
to 3.6 s of CPU at every load, and took 3.5 s to 4.2 s once the host's shaders were compiled. About four
fifths of that time is `thrum-water-model` answering the 48 stations on one core, at 64 components. About a
sixth is the whole cut, on up to twelve threads, which the test takes only to count the columns that hold
three surfaces. The device's part is about 0.1 s. Beside other tests the workspace check ran it in 5 s to
10 s that day or stopped it at ten seconds, and on a loaded hour stopped it again at 30 seconds alone
([measurements](../../../.orchestrate/evidence/WATERS/WP25/workspace-timing.md)).

So the time is the CPU's, and most of it repeats what the model's own test proves. The repair divides the
proof by [the settings' two rules](../../../ORCHESTRATE.md#test-tiers):

- **What only the device shows stays.** Every answer is the model's public answer at its use tick within
  WP13.1's tolerance. A station's answer is the same however the stations are grouped into game bodies:
  posted in one tick as bodies of six and in the next as single-point bodies. Both postings put every
  station in one batch, where the dispatch shares coarse nodes among nearby stations of a sheet whatever
  bodies they belong to, so the comparison shows the grouping and not a station with its neighbours absent,
  which this test does not claim. Each tick makes one dispatch, and both of the cut's passes run in it: the
  coarse-node counts of the tick's replies sum above zero, and so do their fine-node counts. The counts are
  summed over the tick because a shared node is charged to one body, so a body can be answered rightly at
  zero coarse nodes, and a station past the throw reach rightly makes no node of either kind.
- **The smallest world that shows it.** Two bodies of six stations show a body's shared coarse pass and
  more than one body in a batch. A station under a fold shows that the cut finds the highest of several
  surfaces, and a station in deep water shows the pass where nothing is thrown. So the floor is 12
  stations, 6 under a fold and 4 on a line from deep water toward the beach. The sheet needs a thrown
  crest and the device's many-component path, not 64 components: 64 is no limit of the device's, whose
  long-wave buffer holds 192. That path is the one WP19.2 proved and the island's gale runs: the query
  spreads each node's waves over eight lanes of a workgroup and refines the stations in a pass of their
  own, where a sheet of few waves takes the general pipelines and would leave the lanes' sum untested. The
  query selects it itself, today for a map of one sea with 16 long waves or more
  ([the selection](../../../crates/thrum-water/src/query/gpu.rs)), so the test's sheet meets whatever that
  selection asks, with no switch made for the test. The test may keep
  [the shared sheet](#a-surf-query-a-running-game-can-use-wp19) or make a lighter one of its own that does.
- **What a CPU decides leaves.** The test makes no whole cut and asks the model only for the answers it
  compares. A column under a fold is the centre of a cut-cell triangle the throw has turned over, found by
  forward evaluation alone. That such a column holds three or more surfaces, and that the public answer is
  the whole cut's, are held by `surf_cut::many_component_coarse_to_fine_matches_the_whole_cut` in
  `thrum-water-model`, which keeps its 64 components, its sheet and its assertions (WP19.1).

The test stays in the merge tier: a float's height against the model is what a game reads, so it is made
fast and not moved. Every item that named the `surf_gpu` binary is Done, so the file joins the package's
`it` binary in this landing, as [one test binary a package](../../../ORCHESTRATE.md#test-tiers) says, and
its other two tests move with it unchanged.

The measure of the repair is the test process's CPU time alone, user and system together, because neither
the Mac's load nor a shader compile moves it: 2 s or less, from
[the plan's target](PLAN.md#open-for-the-human) for a fast test. The time a frame host takes to compile its
shaders under load is not this test's to remove; [the log](LOG.md#wp25-workspace-timing) passes it on.

The builder records the test's CPU time and its time alone, before and after, in the workspace check's
default Nextest build on the Mac, excluding compilation: `/usr/bin/time -p` on the test binary with
`--exact` gives both. [The planner's measurements](../../../.orchestrate/evidence/WATERS/WP25/workspace-timing.md)
are the figures before.

## Light under water that WP16 left (WP26)

WP26 closes on the restored WP16 renderer in `build/waters` at `4a94a3cdd370`. Three receiver
looks and the single authorised volume attempt exhausted the budget for underwater-light looks.
The branch retains the caustics-only capability test, fixed checkpoint route, tracked WP16 timings
and comparison tool. WP27 takes the receiver caustic net, shallow beam separation and the water
shadow beside the keel together, after the planned WP11 close.
[Builder handoff](../../../.orchestrate/evidence/WATERS/WP26-handoff.md).

### The net on the hull and a sunk float

**Controlled comparison (WP26.6).** The sealed study at `8087d18018d6` and its Metal supplement
show the sunlit hull side and sunk float in the trade-wind lake at 15° and sea at noon, at 10 s.
The comparison samples each visible receiver point at its own refracted Sun exit, before the production
read, in both bracketing rungs at mip zero. The baseline, 2× and 4× linear refinements cover the
same world extent in the generator and landing raster. The receipts and patch hold the pose,
wave footprint, rung depths, physical filter and displayed gain fixed.
[Registered crops, receipts and patch](../../../.orchestrate/evidence/WATERS/WP26/receiver-resolution/README.md).

Judge ridge junctions at corresponding places within each face. Recovery requires both refinements
and both rungs to show joined cells missing at baseline. Persistent separated streaks identify the
topology of the sampled field on that face. Disagreement or insufficient coverage leaves the case
unresolved. Both hull views retained streaks. The float remained unresolved at both stations.

### The net on the deeper beds

The baseline and three looks establish two different problems. Light already breaks into patches in the
stored lake rungs. Offshore, particularly at 15°, many exits fall outside the window. Look 1 shifted the
aperture toward the refracted Sun and covered more bed. Look 3 still showed broken contours inside it.
Preserve the actual lake and offshore stations, bed heights and the views from 0.5 m and 3 m. WP26
shows the low-Sun offshore result and records the coverage limit. Its receiver quality bar remains the
fine shallow net, broader moving bed light and moving light on the objects where WP16.6 judges them.
[Bed comparison](../../../.orchestrate/evidence/WATERS/WP26/baseline/metal-beds-0.jpg).

**Why the joined net moves to a spike.** In Subnautica at 4:55, lines meet on sand close to the diver.
The upright structure at 4:48 in Horizon Forbidden West carries diffuse light. In Sea of Thieves at
2:16 the hull reads by its silhouette. The footage gives useful comparisons for orientation and water
clarity. It supplies no demonstration of closed cells on both a near-vertical hull and a curved float,
or through the water above Thrum's 13.44 m offshore bed. [Frames and time-coded footage](../../../.orchestrate/evidence/WATERS/WP26/study.md#released-game-footage).

- Longchamps describes projecting a distorted static caustic image onto world positions reconstructed
  from depth in Hitman. That is cheap across many materials, but the pattern moves independently of
  the drawn waves. [From Shore to Horizon, GDC 2017, Underwater Pass](https://media.gdcvault.com/gdc2017/Presentations/Longchamps_Nicolas_ShoreToHorizon_NOTES.pdf).
- NVIDIA's ray-guided water caustics refract rays from the drawn surface, trace actual scene hits and
  reconstruct each footprint from adjacent rays, or connect hits into triangles and cull discontinuities.
  That accounts for sloping receivers. The reported 0.5–2 ms is for RTX scenes, and the receiver buffer
  alone supplies no light along a shaft. Wang's 2025 hybrid fills misses in the image-space intersection
  with hardware rays and adds reconstruction. Neither supplies a portable, costed replacement for both
  consumers here. [NVIDIA implementation and timings](https://developer.nvidia.com/blog/generating-ray-traced-caustic-effects-in-unreal-engine-4-part-2).
  [Wang, *Hybrid Rendering for Real-time Water Caustics*, §§3–5](https://kth.diva-portal.org/smash/get/diva2%3A1948920/FULLTEXT01.pdf).
- Refining the entire ladder at the diagnostic spacings multiplies texels and raster work by about
  four or sixteen per affected rung. It also increases filtering and mip traffic independently of
  display scale. Three looks already tested virtual focus, footprint and contour shaping. A bounded
  local refinement is worth costing only if WP26.6 actually finds the missing joins.

There is also a raster alternative for arbitrary diffuse receivers. Meenrattanakorn and Lambers trace
photons using depths from the light and the camera, then denoise the hit image. This avoids a hardware
ray requirement, but it reconstructs surface hits from visible geometry. Thrum would also need a
consistent source at points in open water. Resolving a hit more accurately cannot guarantee closed
cells where an upright face cuts the focused light sheets lengthwise.
[Cascaded Image-Space Photon Tracing, VMV 2022, §§3–5](https://diglib.eg.org/bitstream/handle/10.2312/vmv20221212/127-134.pdf).

### Beams in shallow water (WP26)

The four baseline views distinguish two losses. From 3 m in the lake at noon in a breeze and a trade,
the 128- and 256-step whole-ray sums show coherent bands. The shipped march loses them. Those sums also
removed the footprint filter, so step count alone is unproven. From 1 m under the sea at 15°, the shipped
scattered light already has bands. They disappear against the bright underside. Substituting part S3's
water restored neither station. Subnautica's upward shot around 5:10 and Rare's Sunken Kingdom descent
around 0:18 show bands with water between them. Their depths and strengths vary. [Pre-change study](../../../.orchestrate/evidence/WATERS/WP26/study.md).

The final candidate, `5064e400b0e7`, spent the WP16 sample budget on 64 intervals at divisor 4.
Fixed frames showed separated bands. At the 1 m sea station, breeze frames 0027–0029 and trade
frames 0028–0031 lost separation as the surface changed. The receipts establish advancing time
and leave the crest or trough phase unlabelled. WP26 restored WP16’s 16 intervals at divisor 2.
[Motion sequences, receipts and candidate patch](../../../.orchestrate/evidence/WATERS/WP26/volume-candidate/README.md).

### Dark water beside the keel

At keel depth (1.37 m) the matched caster/no-caster pair and signed sums place the strongest
loss on or near the silhouette. The final candidate showed a faint dark volume offshore at noon.
In the lake at noon and at 15° the inspections could not separate a darker open-water volume from
the hull edge, bed shadow and changing surface light. Those lake views remain the discriminating
test. [Matched keel arms](../../../.orchestrate/evidence/WATERS/WP26/baseline/metal-keel-0.jpg) ·
[Motion decision](../../../.orchestrate/evidence/WATERS/WP26/volume-candidate/README.md#metal-visual-decision-for-wp262).

### The bounds every remedy keeps

1. *The drawn waves make the net and the beams.* A bright line on a receiver, and a beam, stand where the
   surface the frame draws has gathered the Sun's light, from the caustic field or the function the surface
   is drawn from, at the display's time. They move as those waves pass, and in a calm there is none. No
   played texture, no noise that is not the waves', and no streak drawn from the Sun's place on the screen.
2. *One Sun path.* Beams lean with the refracted Sun. The Sun's visibility is read at the point where the
   sample's refracted ray leaves the water, by the function the receivers use, and the marched part stays
   signed, so the water in a hull's shadow is darker than the water beside it. The net stays the Sun's own
   light: none in a shadow, none on a face turned from the Sun, and none above the water's level.
3. *One field makes the net and the beams.* The Sun-path factor stays `1 + D(z) · (C − 1)`, with `C` read
   from the field that conserves light: exactly 1 under flat water, at and above the water's level and
   outside the window. A remedy shapes what the receivers or the shafts read from that field, and makes no
   second pattern: a line on the hull is the field's line, and a beam still stands over the bright lines of
   the net. A remedy that changes the field itself, its grid, window, rungs, blur or cadence, changes the
   net on every receiver and the beams.
4. *Caustics and shafts stay capabilities apart, with named knobs.* A profile without caustics creates none
   of the field's resources, the remedy's among them. A profile with caustics and without shafts still
   draws the net and no shaft, as WP16 has it, and not WP15's frame: under a rippled surface in sunlight
   the bed keeps its net, the water between the bed and the lens carries no shaft and stores the light it
   stores with caustics left out too, no shaft pass is declared, and none of the resources that only the
   shafts use is created, the remedy's among them. Only a profile with neither draws WP15's frame. Each
   knob the remedy adds has a declared invalidation. A history the remedy keeps is declared with its
   invalidation and honours the frame's reset flag.
5. *Both targets.* The remedy is the portable path's, and draws in Chrome what it draws on Metal.
6. *What WP16 passed stays passed.* WP16.6 owns the receiver controls and WP16.7 owns the existing
   shaft stations and calm/high-Sun controls. Check them on Metal and at noon in Chrome. If a body's
   water changes, WP16.8's descent applies to it. Keep caustic-only open water independent of the shaft
   path as in bound 4.

### Proof for WP26

WP26.1, .6, .8 and .9 use the accepted Metal evidence. Reuse the sealed study and receiver
supplement for those questions. The four failed looks supply stopping evidence.
[Baseline acceptance](../../../.orchestrate/evidence/WATERS/WP26/resumed-baseline.md) ·
[Receiver classifications](../../../.orchestrate/evidence/WATERS/WP26/receiver-resolution/README.md).

For WP26.2, .7 and the visual part of .4, first verify from the package diff that the runtime,
ordinary defaults, water settings and station geometry match WP16. Use WP16’s reviewed fixed
and realtime submissions at the retained stations wherever those inputs match. Replay one accepted
shaft checkpoint through the retained route and check its receipt. A missing or mismatched view
calls for a capture at that station. The reference for shafts is WP16.7, for receivers WP16.6,
and for portable agreement the applicable noon lake and sea views of WP16.11.
[Reviewed stations and captures](../../../.orchestrate/evidence/WATERS/WP16-review.md).

Keep the configured Metal and Chrome machine checks on the restored build. The three Metal
shadow-alignment probes need the centre of the **active** shaft rectangle. Chrome’s shaft readback
needs its width and height for the read, centre sample and wet/dry pixel counts. Derive these
from the submitted view, selected divisor and capacity cap, respecting the texture stride.
Check the probe coordinates and counts at divisors 2 and 4 using the existing fixture extents.
Preserve the alignment tolerance and the dry, wet and split-lens assertions. These are test
repairs. WP26 has no further production renderer attempt.

WP26.5 exercises the tracked 2560×1440 baseline and the comparison tool on the restored build
at the 3 m trade-wind lake and sea stations. Keep the named pass times, shaft total, pass-sum
tripwire and investigations. The earlier 67% M3 Max pairs compare the rejected candidate to WP16.
Both exceeded 8.33 ms under shared load and the repeats attributed no sustained whole-frame
increase to the candidate. That record belongs to the stopped experiment. Attended cadence
remains with APPLE-PRESENTATION WP17.
[Paired cost receipts](../../../.orchestrate/evidence/WATERS/WP26/volume-candidate/cost-67/README.md).

### Underwater light spike (WP27)

**Diagnose first.** Start with the sealed arms, registered receiver crops and clear and weak frames
of the rejected volume attempt. Where needed, replay the recorded pose, wind, Sun and submitted time
with diagnostic readouts. Keep the ordinary frame alongside each readout. Complete one diagnosis
covering all three cues before choosing whether to try a prototype.

| Cue | Comparison that can decide the next step |
| --- | --- |
| Receiver caustic net | Use WP26.6’s four face/station classifications and WP26.8’s lake and offshore bed comparisons. Trace the stored rungs through the receiver read and the recorded window coverage. Classify field topology, sampling loss or uncovered exits per receiver. The mixed 2× and 4× results already rule out local refinement as a justified remedy on the present evidence. |
| Shallow shafts | At 1 m under the 15° sea, compare a clear frame and the failing interval in **each** wind. Register local surface and lens depth, the interval admitted by the mean-plane clip, scattered light alone and the ordinary composition. Identify where gaps disappear or record which causes remain indistinguishable. Use the 3 m noon lake as the integration/filtering comparison. |
| Keel shadow | At 1.37 m in a breeze, register caster-on/off with the visible hull held fixed in the lake at noon and 15° and the sea at noon. Across the predicted refracted shadow boundary in open water, compare the shadowed path length, signed loss, finer sum and ordinary composition. Determine whether placement, integration or available direct light explains the weak boundary, or record the ambiguity. |

**Decision.** Record one finding per cue, its supporting frames and the limit of the inference.
Stop if the diagnosis is negative or inconclusive, or if it supplies no single portable mechanism
with a testable prediction for the three cues within the field and shaft budgets. A nested fine
region would require evidence of recovered junctions on both receivers at both selected stations
and an account of worst-case cells, raster, blur, mips and update rate. The existing diagnostic
does not meet that condition. A negative or inconclusive decision completes WP27 on these receipts.

Only a positive diagnosis and cost account permit **one** prototype in the spike. Use the six
bounds above. Judge ordinary fixed and realtime frames at 1× on Metal first. Check joined moving
lines on both receivers at the diagnosed poses, and on the actual lake and offshore beds from
0.5 m and 3 m at noon and 15°, with uncovered areas identified. Check for continuous separated
bands at the low-Sun sea station through the weak intervals in both winds, and record the 3 m
noon lake comparison. At each keel station the volume must stay visibly darker beside lit open
water as the waves pass. Keep the WP16 shallow net, shaft, shadow and calm controls.

For a promotion recommendation, trace the common field and visibility read in both consumers,
including the transition to the ordinary rungs if refined. Compare field, shaft work including
composition, and timed frame sum with WP16 at the same lake and sea stations at 1440p and capture-off
67% on M3 Max. Record extents, defaults, recipe and load, repeating a pair when timing spreads overlap.
A sustained whole-frame increase incompatible with 8.33 ms, or cost that remains inconclusive,
parks the prototype. A positive Metal result also needs matching hardware Chrome stills and motion
against portable Metal. Stop at the first failed or inconclusive screen with the evidence for it.
Promotion is a recommendation for later work. WP27 can close with the restored renderer in use.

## The ten-minute fleet checks run in the long tier on main (WP29)

The three `ten_minutes_of_gale_stay_bounded_` cases in `water-scene::floating_gpu` run on the CPU. Each
advances a craft and eight floats for 36,000 ticks at one of three craft speeds. A run that ends early
can miss accumulated energy gain, loss of immersion or a late capsize. All three hit ten seconds in the
second workspace run on `f4096dc5fffe`.

Move precisely those three complete WP5.4 cases to the existing `water-scene floating_gpu release` entry.
Mark each with a `long:` reason and document the late fault beside that entry. WP29 authorises the three
additional markers and the corresponding main-tier rule version and baseline update. The ordinary suite
continues to check hydrostatic settling and the running Metal fleet. The already-long actual Metal gale
keeps its own selection.

## Held frames repeat (WP33)

The wave field is a function of time, and a repeat frame leaves the wake and foam banks unchanged
([time](#time-content-functions-and-state)). So at one held time and camera, with temporal sampling off, every
submitted frame is the same image, whichever frame it is and whichever fixture submits it. On the island in a
gale it is not: single frames differ at random from the frames either side.
`water-scene::wet_provider_gpu dry_wetness_provider_is_pixel_exact_in_gale` compares one settled frame from each
of two separately prepared fixtures, one with no provider and one with a dry provider, and fails on it in main's
`workspace-tests`, which holds up every merge that reaches it.

**What is known.** The fault is older than the commit `workspace-tests` named. The same assertion, pixel and
colours failed on 27 November, the day the test landed and three days before the first mirror commit, and the
yard routes have no mirror. In main's ten retained failures at yard camera 7, six had the dry-provider fixture
on the second colour and four the fixture with no provider, so either fixture gives either image. On a quiet
M3 Max the yard's cost route (no float, rings or footfalls) at 384×216 flips two pixels of yard camera 7
between two images in 13 to 27 of 61 held frames, after cameras 0 and 6 have been held in turn; camera 7 held
alone at 2 s repeated exactly. It needs the gale's full horizontal displacement: choppiness 0 or 0.3 repeats
exactly, as does Calm. It needs two or more of the surface's draws: each of the 19 alone repeats exactly, and
leaving any one out does not cure it. The two pixels flip together, and the frame clock, the pass order and the
draw list are the same on every frame. It survives with the optics off, the hollow tiles undrawn, every water
knob at its other end, a strict depth compare and a pause between frames. So one frame-wide difference with two
outcomes tips the pixels where two draws nearly tie. Whether it lies in something the draws read or arises in
the draw itself is not known.
[Planner's probes](../../../.orchestrate/evidence/WATERS/WP33/diagnosis.md) ·
[PUDDLES planner's probes](../../../.orchestrate/evidence/PUDDLES/main-fix-2026-12-02/README.md)

**The observed failures.** There are three, each named with the view that shows it:

1. Sea pixels at yard camera 7. Pixels (117, 99) and (119, 110) flip together, in about a third of the cost
   route's held frames and about one in twenty on the route the failing test draws. Pixel (117, 99) is main's
   failing pixel 38133.
2. Lake patches at yard camera 6 on the route the failing test draws: 100 to 340 pixels on one held frame in
   ten to forty, many in 2×2 blocks. The cost route's camera 6 never showed it.
3. Lake pixels on the plain island from `LAKE_HIGH`: 16 to 117 pixels, by one level where sampled, on about
   one held frame in two hundred.

The one to twenty pixels seen at cameras 0 and 12 of the test's route are not located on their own. Their holds
passing is their proof.

**The repair.** For each of the three, locate the operation responsible: the earliest operation in the frame,
a pass, a draw or a stage of one, whose result differs between a differing frame and a commonest frame of one
hold and is not meant to. The record shows what that operation read and what it produced on both frames. It
read either the same bits, so the operation itself does not repeat and the repair may be in the draw, or state
that differs between the frames, so the repair is where that state is produced or where it reaches colour. Two
failures may have one operation, shown at each one's view. A failure that does not appear in 2,000 held frames
of its view on the repair's parent commit is recorded with that run, and its hold passing is then its proof.

Change the located operation so that its result is determined by the frame's effective inputs: the time,
the camera, the parameters, the prepared scene and the banks' state. The record gives the reason one set of
effective inputs gave two results and shows the operation's result equal on two frames of one fixture and on a
frame of a second fixture prepared independently. The repair removes that reason. One that leaves the operation
able to give two results, and keeps, caches or votes on whichever an earlier frame happened to give, does not
meet this: it repeats within one fixture and still lets two fixtures settle on different images, which is the
comparison that fails on main. A value the effective inputs determine may be computed once and reused while they
hold, as a field-cache sample set from them before its first read is: each fixture computes the same value
for itself, so the reuse cannot make two fixtures differ. The sample the
[cadence knobs](#time-content-functions-and-state) let the display carry between evaluations stays as it is.
Either of a view's two observed images may be the one that remains, so refresh any exact baseline the repair
changes under [the baseline rules](../ARCHITECTURE.md#exact-baselines).

State that differs by design between the frames of a hold stays as it is. The surface is told of the history
reset on a hold's first frame and reports valid history on the frames after it, which
[WP14's first-frame check](#mirror-views-scenery-the-camera-cannot-see) relies on. With temporal sampling off
that state changes no submitted pixel. The water keeps its look: the wave profiles and the surface mesh stay
as they are. No test gains a tolerance, a vote, a retry or a shorter hold, and `wet_provider_gpu` stays as it
is. `thrum-water`, `thrum-sea` and the water scene are this module's to change. If the operation is another
crate's, end `BLOCKED` naming the crate, the operation and the record.

**The held views.** Each is Gale with the water drawn, on portable Metal at 384×216 with temporal sampling
off, held after one history reset. A fixture takes its row's views in the order given. At each view, no pixel
of any frame of any of the row's fixtures differs from the first frame of the row's first fixture.

| Scene | Fixtures | Views, in order | Held time | Frames at each view |
|---|---|---|---|---|
| The yard as `wet_provider_gpu` builds it, prepared as that test prepares it | Two, prepared independently: one with no provider, one with a dry provider | Its eight views: yard cameras 0, 3, 6, 7, 12, 15, 18, then 7 at pan 155 and tilt 50 | 2 + index/120 s | 120 from each fixture |
| The yard's cost route, with no float, rings or footfalls | Two, prepared independently from the same arguments | Yard cameras 0, 6, 7 | 2 + index/120 s | 60 from each fixture |
| The plain island, with no yard, rain or provider | One | `LAKE_HIGH` | 2 s | 120 |

The cost route's camera 7 is the detector: before the repair about a third of its frames differ, and two
fixtures that each kept their first image would disagree there in a third to a half of runs. The first row is the
comparison main's failing test makes, held. On both yard routes a hold's reset frame already equals the frames
that follow it, so a hold needs no settling frames. On the first row's route, 640 held frames across two
fixtures took 28 s in the test profile on a quiet Mac, so the table's 2,400 frames are under two minutes there.

**The guard.** The holds are long tests in `water-scene`'s `it` binary, in a module `held_frames_gpu` whose
cases start `gale_`, under the existing `water-scene it release` entry, with the fault they catch written
beside it. The main tier runs that entry through `cargo test --ignored`, which stops no case that hangs; the
120-second guard is nextest's and covers the feature-test entries only. How the holds are divided into cases is
a choice about run time. Each case keeps its row's fixtures on the row's views in the row's order, and the cost
route's cameras 0, 6 and 7 stay in one case in that order, because that sequence is what reproduces the fault.
WP33 authorises these `long:` tests and the corresponding version and baseline update for the `main-tier` rule.
`PUDDLES` WP7 waits for WP33, because it draws the yard in a gale.

**Not part of this.** `water-scene::controls field_overlay_restores_the_same_submitted_water_when_disabled`
also fails now and then on main, in loaded runs only: 60 quiet rounds at Trade and at Gale restored the first
image exactly. Record whether the repair's cause reaches it. Its own repair is not WP33's.

## A cost tripwire that trips is answered by the builder, not by the script (WP41)

Added 13 December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december), finding SC3-1. `scripts/water_cost.py` has tripwires, as
[the cost account](#cost-account) asks: a whole frame over the refresh interval or the 33.3 ms floor, a pass
at least 25% over its prior record or its paired scene, a term flagged against a paired arm, and pass
timestamps missing from part of a take. When one trips, the script
appends an investigation whose disposition is a sentence written in the script, and `check` then asserts that
the investigation is there. The script writes the answer and marks it, so a tripwire that trips can never hold
anything up and nobody has to look.

From WP41 the script writes the measurement and leaves each flag open, and the builder answers it. The
command line of `check` does not change, so the checks of WP37 and later work packages stand as written.

**An answer belongs to one record, and `check` judges that record.** A second measurement under another load
trips a different set of the 25% flags, so an answer cannot be held against a fresh measurement: the verdict
would follow the Mac's load. So `check` works in two steps:

1. **Find the record to judge.** It is the newest record on file for the same scene and options that is
   still current. When there is none, `check` measures and writes one, whole, with every flag open; this is
   the only step that measures. A command that takes several takes, such as `--quality all`, has one record
   for this purpose: the one that gathers them.
2. **Judge it.** `check` passes when every flag in that record is answered in the dispositions file kept
   beside the record and belonging to it alone. Otherwise it fails, naming the record and each open flag.

So a builder closes the flags in one step that no load can change: run `check`, read the flags it names,
write the dispositions for that record, and run `check` again. The second run finds the record current, takes
no measurement, and returns the same verdict however often and under whatever load it is repeated. The
script's or a reviewer's later run of the same check does the same.

**A flag** is named by where it tripped and never by a figure: the scene, the view with its recipe and preset
where the record has them, the arm, tick or repeat frames, the tripwire and the pass or term. **A disposition**
names the flags of its record that it answers, one or several where one finding explains them, and says what
was found and the work package or plan item that follows it up. One with no finding is refused. One that names
a flag its record does not hold is refused as stale, so a file copied from another record cannot pass. The
output of `check` gives the record judged, each disposition's text and the file it came from.

**Current** means that the sources of the measured water are as they were when the record was taken: no
difference, committed or not, between the record's commit and the working tree in the files the scene's
measurement is built from that belong to the module whose item runs it (the crates, shaders and scene content;
which paths, for each scene, is the builder's to settle from the module list), nor in the script. A record
taken with such a file changed and not committed is never current. A change to one of them makes the next
`check` measure again, and the earlier record's dispositions close nothing in the new record: the builder
answers it afresh, carrying over what still holds. This is what keeps an answered record from standing in for
water that has since changed. Merges from other modules do not age a record, because a check that measured
again whenever main moved would fail on flags nobody in the work package had seen. Removing a record makes
the next `check` measure. A run that leaves flags open has still written its whole record, so a trial can be
read and compared without answering it.

A timing still fails nothing by its size: the owner's rule of 6 and 15 November stands, that a figure taken
beside other builders is a tripwire and fails only on a collapse or a missing measurement. A take with no
timing at all is a missing measurement and fails as it does today. A take in which the host refused some
timestamp batches keeps its completion brackets, and the gap is a flag like the others, because failing it
outright would again tie the verdict to the load. What changes is who answers a flag. A record taken before
WP41 keeps the text it has, marked as written by the script, where a check reads it as a committed or prior
record; it never stands in for a measurement.

## Engine fixes from the code review of 12 December (WP42 to WP48)

Added 13 December 2026, for round two of [track 12](../ARCHITECTURE.md#track-12-the-code-review-of-12-december).
The review read `038917660`. Each of this module's eight must-fix findings was read again at `a24cb27b9`, 157
commits on, and all eight stand: WP36 changed `caustics.rs`, `foam/gpu.rs`, `prepare.rs` and `lib.rs` around
them and fixed none. The findings are in `tmp/code-review-2026-12-12/result.json` in the main checkout, by ID.

| Work package | Findings | What is wrong |
|---|---|---|
| WP42 | W1-1 | A bug: the Mac app refuses to grow a window whose water holds a target sized to the render extent |
| WP43 | W3-1, the rain and river parts | The underwater lens's passes run for a camera far above the water |
| WP44 | W3-2 | The caustic field is built at night, when nothing reads it |
| WP45 | M1-1, with the medium W2-5 and PERF2-1, which are the same finding | A frame copies the whole water map, and a support rebuild repeats one row eight times |
| WP46 | W3-3, with the medium W1-2, the same finding; the rest of M1-1 | A moving stage floods the bed and re-uploads whole layers on every frame |
| WP47 | W2-1 | Each depth and current of a wake region sums the same sources again |
| WP48 | W2-2 | A moving craft's wake windows are labelled again on the frame path at almost every tick |
| WP37, as planned | W2-6; W3-1, the wake part | Whitewater's cost, and the lens admitted over a live wake |

They are ordered by what each can break. WP42 is the one bug. WP43 and WP44 stop work nobody sees and change
no picture. WP45 changes no answer. WP46 to WP48 change when work is done. All seven land before WP37, so
its closing record measures the water as fixed. Every one is taken on what a test can count: a pass that did
not run, a flood that did not happen, an answer that did not move. A timing is a record beside the count,
under [the cost account's rule](#cost-account), and decides nothing.

### The window grows with the lens or the overlay on (WP42)

Lens history and the field overlay's depth are sized to the render capacity at preparation, which is the
extent then. A larger extent makes `needs_render_capacity` true. The render contract answers that with a
detached job (`extent_resize_job`), which the Mac's render actor asks for on every change of extent, and the
water has none, so the default refuses and the window keeps its size. `examples/water`'s river reaches it.

The water gives the contract's job, as the clouds do: it builds the replacement targets at the new capacity
from a snapshot, off the render owner, and the live targets serve until the host publishes the candidate.
Mirror views resize in the same request through the job the water already has. Only the capacity-sized targets
are replaced. The tick's state (interaction levels, foam stocks, the query ring) is not touched, as
[a change of preset](#quality-settings-and-presets-wp36) leaves it. Lens history starts invalid at the new
capacity, so the first submission after the grow reports its history reset and the next reports it valid.
Chrome's synchronous path already rebuilds and is unchanged.

### A dry camera in rain and over a river (WP43)

[Admission](#under-water) sums a height for each layer and admits the lens when it cannot place the near
plane above the sum. Rain rings and a river's flow bands have no term: each admits the lens outright, at any
height, so a camera 30 m up in rain runs the lens cut, the coverage resolve, the medium comparison and the
shafts. Both fields are bounded by what the CPU already holds, so each gets a term like a cascade's:

- *Rain rings*: a ceiling the summed rings pass nowhere, from the ring table's highest ring and the most rings
  that can overlap at the heaviest rate the history holds within one ring's life. It holds until the last
  ring born before the rain stopped has died, which is why the present code admits on a retained ring.
- *Flow bands*: a ceiling from each band's modes at the largest flow gain over the rest places, as a cascade
  takes its ceiling at its largest gain.
- *A chart's still surface*: its highest level over the rest places, in place of one body level.

The terms are taken over the same grown footprint as the others, and the bound still errs one way: where a
term cannot be had, the lens is admitted. The values come from what `RainBands` and `FlowBands` publish;
those files are `PUDDLES`' and `RIVERS`', and the bound is the water's, in its own admission.

The wake keeps no term here. Its dry-lens cost is the one the 8 December record measured, and
[WP37](#speed-at-each-preset-wp37) holds its trial with the look that guards it.

### No net of light at night (WP44)

The caustic rays, rung draws, mean, blur and mips publish a neutral field when the Sun goes down.
They sleep until the first sunlit frame. A quality change or history reset can also republish the field.
The ground still needs to know whether it lies under water. Switching the bed to an air path at sunset
let a grazing reflection flash through metres of water. At night the receiver keeps its refracted exit
and takes unit gain without reading the ladder.

Inside a mapped bed this costs one column lookup. Beyond it and on an unbounded sea, the uniform gives
the level. A change to the displayed map, including a fractional tide, refreshes the existing 512 × 512
column texture in one draw. A single sea with a new level needs only the uniform write. Steady water
adds no night passes. A rejected frame leaves a map change pending until submission.

*Not built: skipping the field when no receiver is in view.* The window follows the camera, so its box lies
under the camera in almost every view, and a test against the view frustum would skip only a camera above
the water looking over the horizon. The review's second reader found no cheap test either. If WP37's record
shows the field's cost matters with the camera dry, the lower levels of the caustic setting are the lever.

### One sample of the map, shared and built once a tick (WP45, WP46)

A body's stage is [interpolated to the display's time](#time-content-functions-and-state). Two readers do
that on every frame, each for itself: the live waves' display sample and the map on the GPU. Each calls
`Map::sample_stages`, which copies the whole map, and while a stage moves each rebuilds wet support, a flood
of the bed, for every moved body and every chart. The map on the GPU then rewrites a full layer for each of
them. With no stage moving, the live waves still copy the map every frame.

**WP45: the same answers for less.** Sampling shares everything a moved stage does not change with the map it
came from, so a sample at unmoved stages copies no lattice data. A chart's support and rows are rebuilt only
when a stage or gauge they read has moved, where today any moved stage rebuilds every chart. A support
rebuild takes each origin's row once, where it takes it for each of eight neighbours. A frame whose stages,
gauges and gains equal the last frame's takes the sample it has. Every answer is the one a map set to those
stages from scratch gives, to the bit.

**WP46: connectivity is a tick's, the level is the frame's.** Wet support is built for a tick's stages, once,
on the tick they change. A frame between two ticks draws the interpolated level, which is the 4 KB record,
over the support of one of its two ticks. Both readers take one sample, so the bound the CPU proves and the
map the GPU draws never differ. A layer is uploaded when its body's support or rows changed, once a tick at
most. Which of the two ticks' support a frame takes is the builder's. Declared approximation: between ticks
the margin of a body whose stage is moving can be wet or dry up to one tick early or late, about a sixtieth
of a second. The body query reads tick maps and does not change.

### A wake's sources are summed once a region (WP47)

A region's step is one dispatch set for each ladder depth and each carriage current. Only the first skips
nothing: every later set runs `advance` again, whose sum over the region's source patches depends on the wave
vector, the sources and the band share, and on no depth or current. From WP47 that sum is made once for a
region, where the region is loaded, and each later solve reads it. The update, the transforms and the blend
are as they are, and so is every height, to rounding.

The inverse transforms for each solve remain, and they are the operator: a solve is one region at one depth.
WP47 records the pass at one solve and at the lake view's many, before and after. Whether the default count
of carriage currents is worth its cost is then a level of a quality setting for a planner to weigh, not a cut
made here.

### Labelling leaves the tick that uses it (WP48)

[Regions are labelled](#interaction-waves) on the CPU when a window moves or a stage changes. A window moves
by whole cells and a near cell is 0.25 m, so behind a craft under way that is almost every tick: a flood of
65,536 cells, the shore absorption and the carriage weights, then 1.3 MB of cells and about 3 MB of weights
uploaded, for each level, on the frame path. The review read 1 to 5 ms a tick with peaks over 10 ms from
records taken at the test profile's optimisation level. The work is real at any level; its size in a release
build is the first thing WP48 records.

Three rules replace "label when the window moves":

- **A window moves several cells at a time**, 8 or more, so one label set serves many ticks. The craft is
  still held ahead of centre, and stays inside the window's undamped interior.
- **A label set is prepared before the tick that uses it.** It is begun for a window's next place, or for a
  changed map, and comes into use a count of ticks later that is fixed for the level. Until then the window
  stays where it is on the labels it has. The labels in use are always the exact labelling of the window in
  use, on the map they were begun for, so [nothing passes between regions](#interaction-waves) as before.
- **No tick carries a whole set.** Moving 8 cells at a time only makes the spike rarer; spreading the
  preparation is what removes it. One set of a level is in preparation at a time, and a change that arrives
  meanwhile waits for the next set. Counting the cells the flood, the shore absorption and the carriage
  weights process, the labelling done on the thread that runs a tick is at most half of one window's
  labelling from scratch, in any one tick and over all three levels together. On a worker that count is
  nothing; in slices each level's lead is long enough to hold it. Chrome keeps the same bound.

The tick a window moves on is therefore a function of the ticks and the body's path, and never of how long
the labelling took: two runs give the same waves and the same query answers, and Chrome keeps the same
schedule. How the work is spread inside that bound, in slices on the frame path or on a worker where the
target has one, and each level's step and lead, are the builder's, from the release-profile record. Declared
approximation: a cell that a rising stage has just wetted holds no wave, and one just dried keeps its own,
until the next set comes into use, at most twice the lead.

The first frame's labelling, 61 to 66 ms in the same records, is preparation and is not WP48's.

## Surveyed surface cost (WP50 and WP51)

Use [the engine replay](../RIVERS/DESIGN.md#surveyed-valley-cost-wp18-and-wp19) and its measurement
and promotion rules. Both packages extend the replay guards and record verifier from RIVERS
WP18. WP50 repeats the submitted river depth and body-query proofs at both quality settings.

WP49's reflection can add a secondary view. Hold that selection fixed and
report its cost separately. The flow spectrum passes alone do not measure the cost of using flow.

The earlier bend and straight probes suggested a larger change with registration than with
live chop gains, particularly when water filled the view. Their diagnostic settings were not
verified alike. Test the hypothesis on WP18's matched registered arms before choosing defaults.
If field updates dominate, first compare the existing flow-band cadence settings with continuous
water time. Keep cadence one available and reject stepping or a stale field on return to view.

### WP50 — spend refinement where depth can change the image

map_gpu::sampled_river selects the refined draw for a registered reach with bands even at one
gauge. flow/river_column.wgsl gives it full refinement weight. river_depth_steps.wgsl allows
12 trials per owned fragment. Each trial can resample the chart and, on the untransformed path,
evaluate three short-wave bands and two flow bands. Nonzero swell can add its own inverse and
cubic reads. Zero swell already exits early. The transformed path instead corrects the datum.
Count actual paths and exits. A worst-case loop bound is not a measurement.

The depth guard and the proof use the same shader predicates. The CPU check
substitutes constant inputs and checks accepted and refused cases with Naga.
The two device recipes also check the submitted depth setting. In a separate
replay an observer supplied before preparation reserves one binding. It records
a trial histogram, exit reasons and one coverage bit per pixel. The group of 64
counter shards limits contention. Clear before the draw and publish only after
submission. Without the observer there is no counter binding, clear or readback.
See [the replay](../RIVERS/DESIGN.md#surveyed-valley-cost-wp18-and-wp19).

Expose river depth quality in the existing water settings. Retain the current full solver.
For a single stage with no joins, specialise chart lookup to the known body and sample,
retaining bed and ownership checks. Skip unused gauges and receiver searches only where
preparation proves no overlapping body.
For play, reuse the initial owned hit where coordinates agree, then use the existing sign bracket.
Stop early only when the bracket bounds both the depth uncertainty within the depth guard
and the horizontal shift within a pixel footprint on one wet sheet at the actual internal extent.
A small height residual alone gives no such guarantee at grazing angles. Keep the existing
tight residual exit. Use the existing bracket and best-owned fallback for unstable slopes,
grazing views, ownership changes, shallow contacts, joins and submerged views. From below the
surface, limit a trial to one mesh spacing horizontally from the raster hit. At a grazing angle
a small rise can otherwise jump to a different crossing and flash a patch of the underside over
the bed. Both settings keep the best local hit or the original triangle. Keep full precision
where the existing depth/query guards require it. Derive colour, motion, reactive output and
depth from the same accepted hit. Preserve the evolving bands and filtered normal detail on both
settings. Never change CPU queries, gauge state or time to buy speed. Bound work by the original
trial cap, with no new full-frame buffers or history. Test the fallback independently of the
choice of threshold. Count trials per owned sample by view and compare matched cost and motion
before promoting a setting. Retain the portable path on both targets.

### WP51 — keep dry ground out of the draw

The prepared index buffer can omit complete groups of 64 quads. It preserves vertex
addresses, diagonal choice, ordering and the culling envelope of every surviving group.
The [support test](../../../crates/thrum-water/src/prepare/support/chart.rs) constructs
one temporary prefix sum per chart. A fixed level admits the footprint and connected
support origins. For a varying gauge the upper envelope includes all samples, the
stage ceiling, wetting and the shore margin. An outward horizontal displacement bound
and interpolation halo cover a triangle's possible initial hit. The iterative depth
solve is downstream of that ownership decision. It still reads the complete bed, chart
and flow field, including discarded dry ranges. The underwater rest lookup keeps its
original vertex lattice.

Unknown displacement, connected ends, changing spectra, additional crest motion,
surf, or an excessive scan retain the rectangle. The sum needs one u32 per centre
plus its padded row and column. The scan is linear in bed size plus chart quads, once
during geometry preparation. No visibility decision requires an index rebuild.
`WaterReport` distinguishes the topology from indices actually drawn. The inspection
control selects the uncut rectangle or bypasses depth refinement before preparation.
The latter exists only to measure the cost of the depth solve.

#### Comparison contract

In thrum-water prepare.rs the inland grid spans surface_bounds, a padded rectangle, at 0.5 m
or span/1024, whichever is larger. A full 130 × 230 m rectangle at 0.5 m is 239,200 triangles,
even for a meander. The vertex shader reconstructs chart rows. Fragments evaluate ownership
and derivatives before the discard in surface_shading.wgsl. This work scales with projected
rectangle coverage, including dry banks. Do not equate the bed dimensions with the actual draw.

An earlier CPU geometry probe on edbdf5d92 used the interaction fixture's Chart with a sinusoidal
centreline (30 m amplitude, 12 m width) on a 128 × 230 m bed with 0.5 m cells, registered at
one gauge with flow bands. Map::surface_bounds returned 72 × 230 m, or 66,240 grid squares.
Only 11,921 touched one of the 11,016 footprint samples. This is potential dry work before
conservative margins, not a cull count or a time saving.

Keep the lattice, winding and shared vertices. At preparation compact the triangle index ranges
against conservative chart support, including the interpolation halo, every reachable gauge and
wetting transition, joins, displacement and the refined hit's possible shift. Where a bound
is unknown keep the full range. Preserve neighbour access, lens and underwater rest lookup,
the receiver and other bodies. No changed sample mask at a bank or a seam. Charge the one-time
scan and resident indices (six indices per retained quad) and show submitted counts separately.
No per-frame flood, allocation, index upload or GPU readback on camera or clock changes.

## Resampled foam stocks under a level-size change (WP52)

[Changing a preset while the water runs](#quality-settings-and-presets-wp36) re-samples the foam stocks when
`water.foam_level_size` changes (`8a6a297e6`): `resample_foam` copies the cells the old and new world-space
windows share into the target bank at `[tick, tick]`, leaves `report.resets` unchanged, and leaves cells
outside the new `0..active_side` window unread (`foam_inside` in `crates/thrum-water/src/foam/sample.wgsl`
bounds loads to `active_side`).

The browser reads `window` from the last 32 bytes of the submitted foam settings. Keep
the window and hold records together there, after the impact and release arrays. This
prevents an unused release slot reading as a zero-sized foam level. The layout test checks
the Rust offsets against both the observer and the shader. Probe the running film with
`node scripts/check_water_browser.mjs --case foam`, remove the hull and compare the
remaining stocks against their later decay.

`foam_gpu::resizing_active_foam_recovers_both_endpoint_banks` in `crates/thrum-water/tests/foam_gpu.rs` has
failed the hourly `gpu-tests` check since `8a6a297e6` because it still asserts the pre-WP36 cold reset
(`report.resets + 1` and all backing cells `0.0`), and its `patch` helper sums the entire allocated
`side × side` plane rather than the active `0..active_side` window.

WP52 updates the test without changing any shader, pass or look. `patch` integrates over the active
`0..active_side` window that the shaders read and step. Shrinking (`256 → 128`) and growing (`128 → 256`)
`water.foam_level_size` each set `active_side` to the requested size, keep the allocated `side` and
`report.resets` unchanged, place both endpoint ticks at `[tick, tick]`, preserve an interior patch's mass and
world centre across both resizes, drop a patch seeded outside the `128` window when shrinking from `256` to
`128`, and age the kept patch over eight ticks within `assert_age`'s tolerance.

## Rock waterline contact at reduced gather resolution (WP53)

At `Preset::Medium` (and `Preset::Low`), `Setting::SeeThroughWater` selects level `1`
(`"reduced"`), setting `water.gather_resolution_divisor = 2` while caustics are off and scene
mirrors may be off (`crates/thrum-water/src/quality.rs`). Where flowing water meets a dark
emergent rock, that half-resolution gather drew a bright dotted rim that crawled around the rock
contour even when the camera was completely stationary and spatial upscaling was active, whereas
`Preset::High` (`water.gather_resolution_divisor = 1`) hid it.

### Root cause

In `crates/thrum-water/src/optics/regions.wgsl` and `gather.wgsl`, a `divisor = 2` gather
point-sampled a single pixel `gather_source_pixel(texel) = texel * 2 + (1, 1)` for the entire
`2×2` full-resolution block. Along an emergent rock's waterline, any full-resolution water
fragment `pixel` inside that `2×2` block has already passed the full-resolution hardware depth
test (`water_z > opaque_z`), so its own opaque ray hit lies strictly behind and below the water
surface. Whenever the shared representative pixel `(2x + 1, 2y + 1)` fell on the **dry,
above-water rock** (`sample.distance <= surface_distance` or `sample.point.y > world.y + 0.005`),
`water_optical_paths` (`optics/surface_paths.wgsl`) rejected `sample`:

- `straight` stayed `empty_hit()`, zeroing transmitted rock radiance (`behind = vec3(0.0)`); and
- `edge_depth` failed to clamp to `sample.distance - surface_distance`, remaining at the chart
  bed depth `world.y - row.bed`.

Both `opacity = smoothstep(0.0, 0.095, paths.edge_depth)` (`surface_atmosphere.wgsl`) and
`whitewater.y *= smoothstep(0.015, 0.095, paths.edge_depth)` (`foam/river_contact.wgsl`) then
jumped from transparent contact (`~0`) to full opaque sky-reflecting water and unfeathered surface
film (`1.0`) on `2×2` block corners. As the river's current and short wave bands moved `world.y`
and water pixel coverage across the sloped rock face each tick (with `visual_cascade_cadence = 2`
at `Medium`), straddling `2×2` blocks toggled acceptance frame by frame, creating a moving dotted
rim around the rock even from a locked camera under spatial sampling.

### Mechanism

- **Per-subpixel opaque distances with single submerged-side radiance shading.** Keep `water gather`
  running at reduced resolution (`width / divisor × height / divisor`, `1/4` of full-resolution
  invocations at `divisor = 2`). When `divisor == 2`, inspect the four full-resolution
  `opaque_depth` texels `[2x..2x+2, 2y..2y+2]` in `gather.wgsl` (`textureLoad(opaque_depth, ...)`
  reads only), unproject and store all four full-resolution ray distances for the `2×2` block
  (for example in half-resolution `Rgba32Float` `captured_distance` — using the exact same byte
  footprint as `Preset::High`'s full-resolution `R32Float` distance image while keeping
  `captured_radiance` at `1/4` size), and evaluate `opaque_colour` plus `environment_aerial`
  **once** per `2×2` block at the **furthest valid opaque sub-pixel** (smallest positive reverse-Z
  `raw_depth`, i.e., the submerged side of any waterline or silhouette straddling the block).
- **Exact per-pixel contact feathering in `water_optical_paths`.** For the unrefracted `straight`
  lookup at full-resolution `pixel`, read `pixel`'s own exact sub-pixel lane `(pixel & 1u)` from
  `gathered_distance` and reconstruct `straight.point` along `pixel`'s own full-resolution ray
  (`optics_uv(pixel)`), pairing it with the block's submerged-side `gathered_radiance` (and for
  refracted `shifted` lookups, rejecting any neighbor block whose selected sub-pixel still lies in
  front of the water surface). Because every rasterized water fragment passed the full-resolution
  depth test at `pixel`, `sample.distance > surface_distance` and (for any above-water camera ray
  looking downward at the surface) `sample.point.y <= world.y + 0.005` hold smoothly right up to
  zero thickness at the rock contour. `edge_depth = min(edge_depth, sample.distance - surface_distance)`
  therefore matches full-resolution per-pixel feathering for both dielectric sheet opacity and
  river contact whitewater, with zero `2×2` dry-rock rejections and zero moving dotted rim.
- **Unchanged full-resolution presets.** At `divisor == 1` (`Preset::High` and `Preset::Ultra`),
  `gather` reads the single pixel `texel` with unchanged distances and radiance.

### Cost and proof

At `Preset::Medium` (`divisor = 2`), `water gather` keeps `1/4` the compute invocations, `1/4` the
`opaque_colour` reads, `1/4` the `environment_aerial` evaluations and `1/4` the `captured_radiance`
bytes of `Preset::High`, adding only three cached `opaque_depth` loads per `2×2` block in `gather`
and zero new passes or textures. Prove `2×2` subpixel lane mapping and waterline depth selection
in `thrum-water` CPU tests under `./dev check`. On a Thrum-owned running-current emergent-rock
scene in `examples/water` on Mac Metal and hardware Chrome WebGPU at `Preset::Medium` (caustics
off, scene mirrors off, river current active), prove both stationary-camera advancing-current
sequences (under spatial-only sampling as well as default temporal upscaling) and a slow bank walk
against `Preset::High` and the pre-fix dotted-rim reproduction, extending an existing water GPU
test case without increasing the workspace device-test count and verifying `Preset::Medium` gather
and whole-frame GPU cost under `water_cost.py`.

## The scene tests wait for the cooked island by the clock (WP54)

Owner, 20 December 2026: "Yes, fix the wait". `examples/water` is the owner's code, and this is the one
change to it that the owner authorised.

About forty of the water scene's device tests begin with `Fixture::warm_cooked`
(`examples/water/tests/support.rs`), which draws frames until the island's content reports `Drawn`. It
gave up after 120 frames. Since `CREATOR` WP7 (`9f62b86d7`) a native scene reports `Loading` until its
initial material hook is accepted, and the hook compiles on its own thread in clock time, with no bound
in frames. At the tests' small targets 120 frames last about a second. On the first whole-suite run of
a new commit, when new binaries start together, the frames can end before the compile does: on
19 December main's hourly `gpu-tests` check failed four cases in four files with `cooked island did not
draw`, and each passed on its rerun.
[Diagnosis](../../../.orchestrate/evidence/COOKED-DRAW/cooked-island-flake-diagnosis.md)

The wait is paced by the clock, as the content is:

- **It ends in three ways.** The island reports `Drawn`, and the wait returns as it does today. The
  island reports `Failed`, and the wait fails at once with the content's own error. Or 90 s pass on the
  clock, and the wait fails, saying that the island did not draw. No count of frames ends it.
- **90 s is the engine's content deadline** (`thrum_asset_gpu::DRAWN_DEADLINE`, "the one wait for
  content to be drawn"), so tests and captures give content the same time. The diagnosis measured 1.1
  to 31 s from process start to `Drawn` under load, and one loaded run of 84 s that passed. `gpu-tests`
  stops a case at 60 s, runs it once more alone, and calls a second stop on a busy Mac unjudged. So in
  the hourly check a wait that load made slow gets the runner's verdict, which blames no commit, and
  the 90 s catch a hook that is never accepted where no runner limit applies.
- **Scene time stays where the callers expect it.** Each frame of the wait is driven at a scene time,
  and the callers then drive their own absolute times: from 0 s in a foam scene case, from 1 s and 2 s
  in the standing film and rain control cases. A wait that ends within the old 120 frames draws the same frames at the
  same scene times as before. A longer wait goes on drawing without taking scene time past the 1 s
  those frames could reach.
- **Only the wait changes.** No other file under `examples/water`, no file under `crates/`, no test's
  assertion or expectation, and no dependency of `water-scene`: `thrum-asset-gpu` is not one, and the
  wait needs nothing the tests' dependencies lack. No test is added, so the device-test count stays.

Undoing `9f62b86d7` on native was the other choice, and is not taken: captures and proofs would again
see the built-in material while the hook compiles, which is what `CREATOR` WP7 fixed.

**Proof.** The four cases the check recorded failing pass on Metal, and each passes on five cold first
runs: a cold first run is the first run of a test binary file this Mac has not run before, which the
diagnosis measured at up to six times the second run's time to `Drawn`. The failure did not reproduce
in 69 runs on the unchanged tests, so these runs show that the wait still works and how long a new
binary takes, and the reviewer's reading of the wait shows that no frame count is left to race. Main's
hourly `gpu-tests` check is where the fix is confirmed, and no item waits on it.

## What to compare on the water

Moved here from the plan on 22 December 2026. Use [Water in play](#water-in-play-16-december-2026).

1. Preserve [WP41's reviewed cost check](RECORD.json) and its consumers.
   [Trim](../CLOUDS/PLAN.md#next-session-on-water-air-and-light) follows dynamic pressure.
   The immersed triangles set the displacement and the [turning contact](../../../.orchestrate/evidence/CLOUDS/crossing-light/turn/README.md).
   Keep the [three-speed Metal check](../../../.orchestrate/evidence/CLOUDS/crossing-light/gale/README.md)
   with the immersed-volume model. Run the 15 m/s head sea past tick 12,556 to check keel contact.
   Thrust carries and aerates the [wake](#optics). The pressure trough now
   turns surface water back toward a wetted transom. Compare its foam, bubble scatter
   and spray in sun and shadow and when the transom clears the water. [Short wind waves](#wind-and-light-on-the-walks)
   now lose energy when wind input falls below viscous dissipation. Check
   the reflection during a change of wind and where the launch cuts through it.
   The surface now integrates the same attenuation on the way down and back
   as the submerged lens. Compare the transition at the waterline and
   check the reflected mist under an off-camera
   caster and at first light when the ridge hides the Sun. Keep speed, straight, moored and dry-hub controls.
2. Compare tap flight and drain stops at several heights on both devices.
   Check asymmetric flooding through bottom contact, exposed ports, wake, moving
   reflection and submerged pilings during a slow pan.
3. Inspect the walks through contact, cloud shadows and recession. WP53 covers rocks,
   WP49 graded reflections. For WP20 vary physical inputs independently and follow
   approach, overturn, contact and spray from shore and inside. Compare both optical
   modes at chart edges, on bright crests and through the viewport boundary.
   The sea walk continues the resolved plunge onto the surveyed beach. Recheck
   [run-up and return](../../../.orchestrate/evidence/CLOUDS/crossing-light/runup/README.md)
   with variable trains and oblique approach. The final four cycles now use
   [finer spacing](../../../.orchestrate/evidence/CLOUDS/crossing-light/spacing/README.md)
   before publication. The [rolling face](../../../.orchestrate/evidence/CLOUDS/crossing-light/roll/README.md)
   carries the crest over the returning flow. Check its coherence along the
   crest and the lifetime of the foam behind it. Keep the still-water,
   pulse, five shore gauges and device query checks. Follow the film from fresh
   swash through gravity drainage. Sediment moisture remains open.
4. Qualify WP42–48 and WP50 with matched device controls. The valley recorder
   separates depth counts from timing. Compare compact depth, colour and motion
   with the rectangle through a crossing. WP37 needs the settings matrix, real-time takes,
   tails and dispositions. Keep the expensive settings. Report every miss below 30 fps.

## The eye passing through a river (WP55)

Added 22 December 2026, the first release's waterline job. The battery's round `player-02` scores a straight cut across the river 4 out of 5 when
the eye dips to the surface: `player.ford` at ticks 302, 482 and 722, and `player.break` at tick 364. It was the worst defect in round 1.

- **What is there.** Water seen from above and the lens seen from below each decide by the surface's height at the eye. The battery
  session landed a narrower river lens and a bed that fades toward the horizon on 22 December (`914071927`, `712b28d9e`, `8f2a38a1b`). This
  work package retakes the four ticks on that result first. If no cut is left, WP55.2 and WP55.3 judge the takes and no rule changes.
- **The rule to reach.** One height decides both sides: the drawn surface at the pixel, not a level plane at the eye. Where the
  two disagree today the plane's edge shows as the cut.
- **Trial.** Draw which side each pixel took, at the four ticks. It shows whether the cut is the lens's edge, the bed's far edge or the
  chart's before any rule changes.
- **Not here.** Rain on the surface is `PUDDLES`'. Splashes and drops on the lens are later.

**Checks for WP38's spray, moved from the plan.** The current [contact pass](#thrown-water-spray-and-splashes-wp38) keeps the attached
sheet and free drops in the existing water bank. [Powered wash and surface film](#whitewater)
use the same hull dimensions and motion. The handoff to PARTICLES and the separate inspection of its
crest spray remain open. Check a sustained run as well as a turn, from the deck and astern. Preserve
the held-field, flat-water and rising-wave energy checks and the integrated source checks in `foam_gpu`.
