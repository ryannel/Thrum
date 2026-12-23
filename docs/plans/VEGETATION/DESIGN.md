# A forest from the bank to the opposite ridge

VEGETATION owns placement, drawing, culling, wind deformation and level selection for trees, understory and planted ground cover. SHOWCASE authors the clearings and sightlines. Derive candidates from the scene's stable world-space seeds, admit them where TERRAIN's planting mask and the scene's exclusion bands permit, and seat their roots on TERRAIN's authoritative height surface. A cook can do this for the fixed route. Keep the identity and wind phase of surviving candidates when a strip is cleared. Group them by cell, species and material.

## From planted tree to shaded crown

FOREST-ASSETS owns the production bake of wind weights, reduced geometry and relightable far views. Resolve the mesh, paired wind mask and crown atlases from one target's pinned family through the existing cook, draw and texture lease paths. Both builders use the producer's format. [Plant family format](../FOREST-ASSETS/DESIGN.md#plant-family-format)

Use opaque geometry for near branches and trunks, with tightly cut, mip-coverage-preserving clusters or geometry for twigs. Reduce branch density with projected size. For a far crown, transform the requested eye into plant space and select neighbouring octahedral views about the pivot-to-eye direction. Use each tile's recorded basis, extent and depth range to reproject its covered surface before blending. Transform its decoded object-space normal with the instance's normal transform and light the unlit colour with the same current Sun and mist as the geometry. Use hysteresis and a bounded overlap at the crossover.

Sample ENVIRONMENT's committed wind at plant height. For existing families, at each full or reduced mesh vertex sample the paired linear mask at cooked UV0, at the authored base level. Red scales trunk or stem sway and green scales phase-varied branch or tip motion. Both vanish at the root. Use the same stable instance phase for coarse sway of the distant crown about the planted root. Attenuate fine motion with distance. Geometry, impostors and their shadows evaluate the same current sample. WP1 drives the FOREST-ASSETS WP4 close spruce, WP5 shoulder fir and fixture understory with fixture wind. WP2 uses the full WP2 plant family and committed wind. At a fixed overlook, reverse the committed crosswind at a known tick, then change the solar hour with the wind held steady. A branch's mean bend should follow the wind edit and the lit side of near and far crowns should follow the Sun.

## Walking past a plant (WP11)

A player brushing through a shrub sees each branch until the branch itself clips out.
The valley report and source trace isolate a selection gap. At finite pivot depth
`clip.w <= 0.05`, projected height becomes infinity, outside even the half-open Full
band. Non-finite depth gives the same value. Admitting infinity globally would also
promote Sun-only plants across the entire rear half of the forest.

Use the requested view's existing wind-expanded cell and individual plant bounds for
a conservative visibility decision. In the finite depth guard region, keep Full alone
for a plant that can still intersect the clip volume, independent of previous activity.
The guard is a projection limit, not the camera's near distance. Use actual clip planes
even for a reflected eye. Culling bypass alone cannot establish that intersection.
Keep a conservative placement envelope available if a tight box is missing. Reject
invalid projection inputs from this exception. Outside the guard keep the existing
pixel thresholds, overlap and submitted history per view. Leave unbanded cell selection
and ordinary Sun-only selection intact.

Reuse the overlap result on the normal path. Bound extra work to a constant per candidate
in the guard region, with no vertex scans, new plant lists, transfers for rejected plants
or GPU waits. Main staging packs visible instances before Sun-only instances. Each restored
shadow-casting instance costs one instance upload in that view and its indexed triangles
per accepting shadow pass. Keep boxes aligned and retain cascade rejection and coarse
impostor substitution. Reflected shadows use the selected secondary count after the batch
volume test. Do not charge a second copy in the Sun-only tail.

### Fast selection proof

Exercise production CPU staging decisions before upload. Generate one still plant in its
own cell with two identifiable leaf triangles and a stem reaching 0.30 m forward of the
pivot. With a 0.05 m near plane, walk from pivot depth 0.07 through 0.05, 0.005, zero
and −0.06 m, then past the whole bound. At −0.06 m the tips still have 0.24 m depth.
Place interior points on all three primitives inside the side planes and verify them
by independent clip coordinates at each pre-exit pose. Compare staged plant identity,
transform and mesh ranges against those known primitives in both Full with lower tiers
available and the identical unbanded batch. Repeat the negative pose on first entry.
Use a reflected slot whose eye crosses independently. Check NaN and infinite depth,
and the finite Full threshold with and without retained Reduced.

For the caster guard compare a mixed cell with and without the crossing plant. Include
several wholly rear boxes, a side-plane miss at guard depth and a positive-depth
off-screen caster inside the light volume, placing the rear boxes and lateral Sun-only
sentinel outside the Full radial threshold so WP21's 3D radial distance evaluation keeps
the same non-Full expectation. Check normal and bypass selection. For a
restored N-triangle mesh expect N extra triangles in a reaching fine Sun layer, zero
in a missed layer and zero extra geometry where the coarse impostor takes over.
Expect N extra in an accepting reflected shadow pass when selected there and zero
in a rejected pass. Count actual staged ranges and index counts. Record before/after
instance bytes and triangle deltas for these poses with the guard results.

## Canopy shadow continuity across small steps and turns (WP21)

Dappled sunlight on the trail under a canopy must move only as fast as the player's step
relative to the overhead branches, never switching a pool of sunlight on or off across a
few centimetres of movement or a turn of the head.

Two staging defects in `crates/thrum-asset-gpu/src/foliage/lod.rs`, `draw/foliage.rs` and
`draw/foliage/impostor.rs` caused canopy shadows to jump across a 5.98 cm step:

1. **Planar `clip.w` depth instead of 3D radial distance.** `projected_height_px` measured
   `w = (view_proj * vec4(world_pivot, 1.0)).w`, the planar forward depth `(pivot - eye) · forward`
   rather than 3D Euclidean distance `|world_pivot - eye|`. Whenever a close off-camera canopy
   tree (~9–15 m to the player's side or rear, casting low-Sun shadow across the ground ahead)
   crossed the infinite lateral hyperplane `clip.w = 0.05 m` — a 5.98 cm walk step or a slight
   yaw turn — `projected_height_px` jumped from a huge finite pixel height to `f32::INFINITY`.
   `FoliageDetailBand::admits` then evaluated `proj_px < hi`, which is `false` even for Full's
   `max_proj_px = f32::INFINITY` (`INFINITY < INFINITY == false`), while `CrownImpostorBatch`
   rejected `proj_px > limit` (or had `casts_shadows = false`), dropping every tree along that
   lateral slab out of Sun shadow casting in one step. Just ahead of `clip.w = 0.05 m`, distant
   lateral trees 50–80 m off-axis (`clip.w` near zero) were conversely inflated into Full
   geometry casters and dropped centimetres later.
2. **Zero hysteresis on off-camera Sun-only casters.** `draw/foliage.rs` and `impostor.rs`
   updated `pending[i]` only when `in_view` was true, leaving `retained[i] == false` for every
   off-camera Sun-only caster (`!in_view`) so centimetre reversals across a radial tier
   threshold toggled caster tiers with no hysteresis band.

### Mechanism

- **3D radial angular projection.** Compute foliage detail-band and impostor projected height
  from 3D Euclidean radial distance `d = |world_pivot - eye|` and the camera's vertical focal
  factor `0.5 * viewport_height_px * cot(fov_y / 2)` extracted from `unjittered_view_proj`
  (`row(1).truncate().length()`, matching `MeshLod::select` in `src/lod.rs`). Derive `eye` from
  the view's camera position (`ContributionFrame::camera` for main and Sun-caster staging,
  `SecondaryViewRecord::camera` for reflected views, and the inverse view translation in
  standalone `projected_height_px` callers). Reject non-finite matrices, non-finite coordinates
  or non-positive heights/scales (`NaN`, refused by every band). For finite `d <= 0.05 m` (only
  pivots within a 5 cm sphere around the eye), return `f32::INFINITY` and teach
  `FoliageDetailBand::admits` to admit `f32::INFINITY` when `max_proj_px.is_infinite()` (Full)
  and reject it from finite-ceiling lower bands.
  - Because `|world_pivot - eye|` and `cot(fov_y / 2)` depend only on eye position and vertical
    field of view, pure camera yaw/pitch rotation at a fixed eye keeps every plant's projected
    size and staged Sun-caster tier bit-identical across 360°, and the infinite lateral
    `clip.w = 0.05 m` dropout plane disappears everywhere in 3D space.
- **Persistent Sun-caster hysteresis and gap-free tier handoff.** Track committed per-plant
  band-admission hysteresis across both camera-visible and off-camera Sun-only casters
  (advancing retained state only in `submitted()`, separate from C07 screen correspondence
  `was_drawn_in_view`). Evaluate one shared radial `proj_px` across co-planted tiers so adjacent
  shadow-casting tiers (`Full ↔ Reduced` and, when `impostor.casts_shadows` is enabled,
  `Reduced ↔ Impostor`) hand off without a missing-caster gap or centimetre-step chatter, while
  leaving `coarse_by_impostor` false whenever no shadow-casting impostor batch pairs with the
  geometry.

### Cost and proof

Radial distance replaces one 4×4 matrix-vector W dot product with one 3D vector length and one
per-frame focal scalar (`row(1).truncate().length()`), while eliminating false Tier 0 Full
caster inflation on distant lateral trees near `clip.w ≈ 0`. Prove CPU radial invariance across
1–6 cm steps through `clip.w = +0.20..=-0.20 m` for close 9 m canopy casters, 50–80 m lateral
non-promotion, 360° camera rotation invariance at a fixed eye, ±5 cm hysteresis stability across
radial `Full ↔ Reduced` boundaries and `NaN` rejection in `thrum-asset-gpu` under `./dev check`.
Extend `cooked_view_gpu::foliage_casters` without adding a workspace device-test case, and prove
continuous dappled sunlight on a Thrum-owned multi-tier conifer canopy trail under low-angle Sun
across centimetre forward/back/lateral steps and stationary-eye turns on Mac Metal and hardware
Chrome WebGPU, with T2 `fixed` and `realtime` captures and capture-off shadow and whole-frame
cost records under the canopy collapse tripwire.

## Stable stand across render scale and movement (WP19–WP20)

Walking forward or letting the governor adapt internal resolution must not make grass
appear in a front ahead of the player or switch whole plants off. At `67cd1c3a4`, four
selection and transition defects in `crates/thrum-asset-gpu/src/foliage/lod.rs`,
`draw/foliage.rs` and `draw/foliage/impostor.rs` produce visible pops:

1. **Render-scale coupling.** Main staging passes `ContributionFrame::render_extent[1]`
   and jittered `view_proj` into `projected_height_px`, and secondary staging passes
   `SecondaryViewRecord::extent[1]` (which `WATERS` scales by `render_extent`) and
   jittered `view_proj`. Halving `RenderScale` (`1280×720` output drawn at `640×360`
   internal) halves every projected threshold in metres, dropping a ~7 px ground tuft
   near 4 m even while TAAU or MetalFX reconstructs the full output grid, and stepping
   `RenderScale` shifts every detail ring in one frame.
2. **Jittered and under-padded culling.** Cell and instance frustum tests use jittered
   `view_proj`, so edge plants can oscillate across the 32-phase Halton cycle. Impostor
   rest bounds use unrotated `pivot` and `1.0 × half_extent` while `impostor.wgsl`
   rotates `pivot` by instance yaw and expands the tilted billboard quad to
   `1.35 × half_extent`. Leaving the camera frustum for one frame clears `retained[i]`,
   wiping band hysteresis on head turns and leaving off-screen Sun casters with none.
3. **One-frame outer dropout.** `FoliageDetailBand::admits` switches an unpaired outer
   plant (`min_proj_px > 0` with no coarser tier) between `0` and `100%` in one frame,
   at one uniform radius for equal-height tufts across flat ground.
4. **Unblended tier overlap.** `Full` and `Reduced` geometry bands share a hard cutoff
   (or double-draw opaque meshes across hysteresis), while `[transition_low_px,
   transition_high_px]` draws both geometry and `CrownImpostorBatch` at full `0.5`
   alpha coverage with no blend weight and double-casts fine Sun cascades until `200 px`.

### Scale-invariant angular selection and conservative culling (WP19)

Evaluate `projected_height_px` for main, reflected and Sun-caster selection from
3D radial distance `|world_pivot - eye|` (from WP21) and `unjittered_view_proj`'s vertical
focal scale against a fixed reference vertical height (`720.0` reference
pixels by default) multiplied by an additive foliage detail scale (`1.0` by default on
`CookedConfig`, validated finite and positive at setup, preserving existing constructors
and struct literals). Projected size is then a pure function of angular height (`cot(fov/2)`
and 3D radial distance), invariant across camera yaw/pitch turns, `RenderScale` (`100%` through `50%`), window DPI, Mac
full-screen output scale, mirror viewport scaling and Halton jitter, while preserving
every `1280×720`-authored pixel threshold, WP11's near-plane guard and WP21's continuous
off-camera canopy caster selection. Expose one
discoverable runtime `QualityKnob` (`QualityInvalidation::None`, `governor_steps: None`)
so explicit quality presets may scale foliage range smoothly while automatic frame-time
`RenderScale` changes never move a plant boundary.

Admit a wind-expanded cell or plant box in main and secondary views against one
deterministic, phase- and `RenderScale`-independent padded clip volume derived from
`unjittered_view_proj` alone, widening its four side planes `(1 + pad_x) w ± x >= 0` and
`(1 + pad_y) w ± y >= 0` by a fixed angular NDC margin `(pad_x, pad_y) = (1.0 / 160.0,
1.0 / 90.0)` covering the worst-case 32-phase Halton shift down to the `160×90` internal
floor (a `25%` mirror at `640×360` half render scale), and falling back to
`1.0 / current_extent` only when a tiny diagnostic target below that floor is rendered. That
single envelope covers both the unjittered and jittered raster clip volumes while keeping
admission identical across all 32 Halton phases and across `100%, 85%, 75%, 67%, 50%`
`RenderScale`. Build each impostor's
rest box around its yaw-rotated world pivot covering the tilted billboard quad's full
`1.35` corner reach in every view and light direction, then expand by
`wind_displacement_bound`. Separate per-view band-admission hysteresis (evaluated from
angular size, retained across brief frustum exits and shared with off-camera Sun casters)
from C07 screen correspondence (`was_drawn_in_view`, committed only in `submitted()`).

### Continuous terminal root-sink and complementary tier dissolve (WP19)

Index tier membership by `plant.id` across bound `FoliageBatch` placements and
`CrownImpostorBatch`es once at `bind` (handling both matched cell lists and hierarchical
sub-cells without per-frame ID searches), establishing one canonical `(crown_height_m,
crown_pivot_y_m)` per `plant.id` (refusing mismatched reference heights or pivots across
geometry tiers of the same `plant.id` at setup) and evaluating `proj_px` once per
`(plant.id, view)` so adjacent tier ramps agree identically:

- **Co-tier and multi-tier dissolve (`Full ↔ Reduced` and `Geometry ↔ Impostor`).**
  Placements over the same plant ID with identical `(min_proj_px, max_proj_px)` (such as
  paired trunk `wood` and bough `cutout` batches) share one tier slot. Ordered tiers over
  a plant ID partition `[0, 1)` into contiguous half-open coverage intervals `[lo_d, hi_d)`
  (`[0, w_01) ⊔ [w_01, w_12) ⊔ [w_12, 1) = [0, 1)`) from `smoothstep` ramps over each
  shared crossover band, using a sensible non-zero default `Full ↔ Reduced` crossover width
  alongside `transition_band_px` and exposing optional crossover-width overrides through
  additive builder methods on `MeshPlacement` or `CookedConfig` (keeping `DetailThresholds`,
  `FoliageDetailBand` and `CrownImpostorBatch` struct literals unchanged). Hysteresis
  retains active state slightly past the ramp endpoints where the exiting tier's weight is
  already `0`, so coverage is single-valued and jump-free on both approach and retreat.
  In forward, secondary mirror, coverage replay and fine Sun shadow passes (`geometry_casts`),
  discard fragments outside `[lo_d, hi_d)` using a spatially high-frequency, temporally
  steady screen-pixel noise `d ∈ [0, 1)` before shading (keeping `read_surface_material`'s
  single `material_hook_point` intact for WP12). Keep coarse Sun layers (`!geometry_casts`)
  exclusively on the paired impostor throughout overlap with `[0, 1)` coverage so distant
  shadows neither double-cast nor pop. Newly entering tier coverage marks C07 correspondence
  invalid on its first submitted frame and emits valid motion thereafter.
- **Terminal outer root-sink (unpaired `min_proj_px > 0` with no coarser tier).**
  Where a plant ID has no coarser geometry or impostor tier below `min_proj_px` (such as
  resident grass tufts and small herbs), keep `[lo_d, hi_d) = [0, 1)` so half-scale views
  show no screen-door stipple. Derive a deterministic signed offset from `plant.id` within
  a bounded dispersion fraction of `min_proj_px` (using a non-zero default when omitted,
  overridable via an additive builder method on `MeshPlacement` or `CookedConfig`, and zero
  on paired tier edges) so flat stands thin one plant at a time rather than along an
  advancing ring. Over the outer fade window, ramp `w ∈ (0, 1]` with `smoothstep` and
  contract deformed vertices and wind displacement smoothly into the planted root in
  current, retained-previous, secondary and Sun-caster vertex evaluations. Commit retained
  `w_prev` only in `submitted()` so discarded frames preserve exact C07 motion vectors for
  rising and sinking blades.

### Frame budget, immediate SDK hooks and two-target walk proof (WP19–WP20)

Pack dissolve and sink weights into `ImpostorInstanceGpu`'s existing unused lanes (0 added
bytes) and at most two extra 32-bit words per staged geometry instance, with no new textures,
bind groups, draw calls or passes. Settled held views keep bit-identical staged data across
jitter phases and `RenderScale` changes (preserving WP5's zero settled writes). Inside tier
overlap, early complementary `discard` shades one tier per covered pixel rather than two;
terminal root-sink shrinks outer cutout coverage as tufts recede. Extend `FoliageDraws`
additively with terminal-fading instance count and effective reference height alongside
`transition_overlap`. `GAME-SDK` WP71–WP72 inherit these behaviours automatically through
`VEGETATION`'s public bindings.

Before WP19–WP20 land, a game on today's public API can mitigate foreground dropout by:
omitting `.foliage_detail(...)` on near streamed ground-cover cells so admission uses
wind-expanded cell frustum culling alone; pinning `RenderScale` via
`FrameHost::set_render_scale` / `BrowserShell::set_render_scale` or scaling authored
`FoliageDetailBand` pixel thresholds by `GovernorFrame.scale.percent() / 100.0` (or
authoring for the `RenderScale::Half` floor with wider `hysteresis_px`); widening
`DetailThresholds` / `CrownImpostorBatch` `transition_band_px`; tagging alpha textures
`.cutout.png` for coverage-preserving mips; and reading `CookedStats.foliage_draws` and
`CookedConfig::observe_foliage_coverage()`.

WP19 proves CPU selection, `RenderScale` and 32-phase jitter invariance (including edge
plants in the Halton jitter strip outside unjittered NDC `±1`, and a representative ~8 cm,
7 px tuft staying active past 7 m at `640×360` internal rather than dropping near 4 m),
persistent hysteresis, canonical per-ID three-tier `[0, 1)` partition and monotonic sink
weights in `./dev check`, and extends the existing `cooked_view_gpu` Metal device case
(adding zero device test cases to the ratchet) for actual rasterized complementary dissolve,
root-sink shadow continuity and C07 motion. WP20 builds a Thrum-owned proving-ground walk
at `1280×720` output across banded foreground grass tufts, two-tier understory shrubs,
`Full`/`Reduced`/`Impostor` trees and the basin mirror (placing reflected basin plants clear
of `WATERS`'s `0.13%` `858×482` mirror-aspect border), and compares the exact same moving
view `before` (recorded against the named pre-WP19 `thrum-asset-gpu` revision rather than a
retained legacy-selection branch on `main`) and `after` on Mac Metal and hardware Chrome
WebGPU under `Native` (`100%`), held `Half` (`50%`, `640×360` internal) and live `100% →
67% → 50% → 100%` `RenderScale` stepping, with T2 `fixed` and `realtime` captures and paired
capture-off workload and whole-frame cost records under the canopy tripwire. Private valley
assets, runs and figures stay local and outside qualification and source control.

## Two-sided foliage at walking height (WP9)

A turn past a leaf or under a branch must keep the moving surface smoothly lit on either side.
The 13 December reduction and the code isolate a lighting failure. WP1 (39ede9fe3) oriented
the shading normal by raster face but excluded both foliage faces from the forward material's
grazing correction. Face orientation alone constrains the triangle plane. For example, with
N ≈ (−0.680,0,0.733) and V = (0.8,0,0.6), the +Z front is visible yet N·V ≈ −0.104.
Reverse both vectors for the rear and the same failure holds. Across the interpolated zero
contour the direct BRDF (also used by local lights) and the composed environment terms all
return zero. Both opaque and cutout batches select that same two-sided path. Flat normals
stay in the visible hemisphere and the rigid front already gets the correction.

VEGETATION repairs its WP1 branch in COOKED-DRAW's shared forward material. After choosing
the side once, extend the existing lift to front faces or explicitly two-sided materials.
For unit V add max(0, 0.01 − N·V) V to the oriented N and normalize when lifted. This keeps
the tangential slope continuous through zero. Flipping on the sign of N·V would reverse that
slope in one frame. Feed the result to Sun, local and environment lighting together. Preserve
ordinary raster fallback backs, geometric shadow bias, coverage, pose and motion history.
This reuses fragment arithmetic with no extra texture, pass, variant or frame data.

### Fast regression

Generate a white two-triangle +Z card with opposite smooth X slopes and Z ≈ 0.733.
Use fixed diffuse sky and oblique light, spatial resolve, no detail, shadows or wind.
Orbit through edge-on in both directions. On each face include views on both sides of
the smooth-normal horizon and fine steps around it. Compare tracked interior points by
triangle coordinates, excluding silhouettes, holes and the instant of zero projected area.
Require coverage on both faces, including points with negative uncorrected cosine. Match
the front to a rigid draw and the rear to a reversed-winding rigid draw with negated normals
under identical light. Compare adjacent changes as well as levels, allowing output rounding.
Use varying lit samples to catch flat replacements and a flat-normal control to isolate
coverage. Demonstrate failure with the old exclusion and a sign-flip mutation.

Extend an existing small cooked-view Metal case, sharing the device and pipelines. Only
rasterization through production overrides and composed lighting shows the submitted pixels.
Keep it in the device tier outside merge, within the shared short check minute when warm.
Use CPU tests for sample selection and rejection of empty, black and jumping traces.
For the walking review repeat with a patterned cutout, opaque leaves and committed wind,
including a low upward pass. Compare matched capture-off foliage and frame costs before
and after on each target using the project tripwire. Use generated fixtures and the proving
ground exclusively. Private valley material is excluded from proofs and source control.

## Batch materials (WP12)

At 3700e1af9 the rigid replacement reaches only the mesh pipelines. Both foliage variants
build directly from the original scene source for main and secondary views. A successful
reload can therefore leave a whole stand unchanged. Support both solid and cutout
`FoliageBatch` geometry, with or without a detail band, including reduced meshes.

VEGETATION extends COOKED-DRAW's internal pipeline replacement in `thrum-asset-gpu`.
Use the same material hook point, factor validation and scene lighting as rigid draws.
Compile the active foliage forward variants with their own wind vertex entry, two-sided
lighting, cutoff and view layouts. Pass the original UV, deformed world position and unit
normal. Apply the hook once per shaded surface. Keep texture layers, mask rejection,
deformation, shadow depth and the WP9 correction intact. A crown impostor shades a
reconstructed atlas sample directly and has no mesh UV. Keep this distinct from the mesh
hook contract and document the boundary for games. WP13 covers both representations.

Prepare and validate the replacement set outside recording under the existing reload owner.
Use one serial for the whole set, including reflected views. Switch together at the frame
boundary and accept only on submission with the existing history restart. A failed variant
keeps the previous set and reports the hook and failing path. Refuse an unsupported
combination at setup by batch mode and view before claiming success. Both standard modes
must work. Drop superseded or stale candidates and restore the accepted set together on
rebuild. Keep the unhooked source path and avoid foliage compilation in rigid-only scenes.
No new hook API, CONTENT-LOOP product or GAME-SDK prerequisite is needed.

Generate a white two-triangle quad with matching texture, light, pose and camera. Compare
default and promoted dark base with roughness 0.937 for rigid, solid and cutout in main and
mirror. Disable wind and temporal resolve for this comparison. Require occupied interior
samples, a darkening in each pair and agreement with the rigid response within output
rounding. Include a second light angle and a roughness-only control with a visible highlight.

On the same still white quad, promote a hook that darkens only the base colour below a
fixed world height through the middle of the quad. In each view sample two covered points
inside one triangle, clear of the split and edges, one on each side of that height.
For rigid, solid and cutout draws, compare each point with its own unhooked value.
Only the lower point darkens. Both changes must match the corresponding rigid changes
within output rounding. A hook given one position for the plant cannot produce both.

Repeat on a patterned mask in crosswind with a shadow receiver and a neighbouring rigid
draw. Compare coverage, depth, motion after history resumes and caster silhouettes at
matched ticks. Only the device can show which compiled variant the submitted frame used.
Extend the existing small Metal cooked-view case. Keep private valley assets, binaries,
captures and receipts out of qualification and source control.

## Batch detail normals (WP14)

A game placing stones, stumps or plants in a batch must learn at setup when the requested
relief cannot appear. At 3700e1af9 the placement loader stages the detail texture while
both foliage forward paths in `draw/foliage.rs` use the ordinary scene entry. WP12's
material hook does not evaluate that normal. Choose refusal now. Supporting relief would
require proving the projection, deformed surface and two-sided lighting in both views.

In `thrum-asset-gpu`, validate the final `MeshPlacement` at `CookedAssets::new` before
CONTENT-LOOP's mapped or fetched resolution and staging. Any `detail_normal` binding
on a `FoliageBatch` fails the whole setup through the existing placement error boundary.
Name the index, mesh, batch mode, field and bound texture. Tell the caller to omit the
binding on the batch. Zero strength still requests residency. Never strip the binding
silently or change a rigid neighbour sharing its texture. A rejected setup costs zero
detail allocations, uploads or resident bytes and cannot replace a live contribution.

VEGETATION owns this batch restriction and the placement API documentation. COOKED-DRAW
keeps its rigid world-projected relief and CONTENT-LOOP keeps its product, validation,
deduplication and publication rules. Neither needs an interface change. WP8's authored
UV tangent maps are separate. Use generated placements only for the regression.

## Instance colour (WP13)

Expose an optional planting-ID to RGB input on the existing cooked scene configuration
through an additive method, preserving existing batch and instance literals. Try the call
first with a shaded grove and a mixed-age stand using the public Rust path. Resolve once
at bind for all occurrences of an ID. Missing means white. Reject duplicate assignments,
nonfinite channels and values outside [0, 1] with the offending ID. Rebinding may change
colour without reseeding wind. This is placement data owned by VEGETATION. CONTENT-LOOP
keeps its existing products. COOKED-DRAW needs only the internal foliage shader composition.
Give GAME-SDK the two examples and the hook boundary for its guide. No catalog or shared
interface change is required.

Pack linear RGB to nearest UNORM8 in one word per staged instance at most, reusing spare
lanes where possible. At a million instances one extra word costs 4 MB per complete copy,
or 240 MB/s for one list rewritten at 60 Hz. Count actual alignment, retained CPU data,
views, overlap and caster copies. Carry the word with WP5's prepared placement through
compaction. No per-frame ID lookup, colour grouping, new texture, pass or per-colour
pipeline. Decode for the forward draw and multiply linear base RGB once after hook factors
and before lighting, alongside texture and eventual WP10 vertex pigment. For impostors
multiply the reconstructed unlit colour once. Leave alpha, emission, roughness, normals,
wind, motion and shadow coverage alone. Both sides of a crossover and a mirror selecting
a different tier use the same value.

Use distinct neighbouring IDs in one batch, swap only their factors, reorder and cull the
first instance, then traverse both bands in both directions. Compare each tier to a
uniform material of equivalent linear colour under fixed lighting, including a hook that
replaces base RGB. Use a white control and a black plant with visible coverage. Measure
WP5's four held views and moving ridge on both targets before adding the input, then
with it omitted and with varied RGB at the same population. Match family, camera, wind,
light and viewport. Include the basin mirror and Sun lists. Keep WP5's zero held writes.

For WP12 and WP13 use T2 fixed comparisons and realtime walks on Mac Metal and hardware
Chrome. Keep capture off for matched timings under load. Use the canopy tripwire, recording
revision, build, inputs and load. Keep the record checker and receipts in the package's
working folder. Use generated controls and the engine proving ground only.

## Leaf transmission (WP15)

Cross a shrub near the 64 m mark of a generated walk, close enough to resolve veins.
Looking toward the Sun, the blade filters light, with less through the midrib. Turn around
the shoot and retain a shaded side. Hold a branch between it and the Sun, then pass a
cloud overhead separately. Each should dim the transmitted light. Keep the existing WP1
Mount Shann reference for natural contrast in moving foliage. Use only generated controls
and the proving ground. Exclude private game inputs and pictures from qualification and Git.

Plants take the engine's [thin translucent closure](../LIGHTING/DESIGN.md#the-thin-translucent-closure-wp3),
which the owner's [lighting design of 20 December](../../design/decisions/LIGHTING-AND-CAMERA.md) chose for
leaves and [C08](../../design/CONTRACTS.md#c08-light-materials-and-transport--v3-with-e1-and-v4) defines.
VEGETATION supplies the values that vary across a leaf and carries them to every detail
level. LIGHTING's closure does all of the lighting, so a leaf, a leaf card and a sail given
the same values look the same.

### What the game supplies

A foliage placement already has a transmission amount and colour (`MeshPlacement::transmission`),
the same over the whole plant. What is missing is a value for each part of the leaf, and any
value at all on a far crown.

- **A transmission map** is a linear 2D texture of RGB fractions in [0,1]: how much of the
  placement's transmission each part of the plant has. The game authors black on wood and
  smaller fractions through veins, and pads covered edges for filtering. Map alpha is ignored.
  Meshes sample it at UV0 with the base texture's gradients, solid and cutout, Full and Reduced.
- **A crown's transmission** is an amount and colour with the meaning they have on a placement,
  and an optional atlas of fractions at the extent and tile layout of its colour atlas. Sample
  the atlas at each accepted final reprojected texel, weighted by the same coverage and view
  weights as colour, on both sides of an overlap.

Use additive cooked scene configuration that names the foliage placement or crown batch.
Keep the association with the batch when reordered, share maps across cells and preserve
existing literals. Try two public callers first: an unbanded cutout shrub sharing one
material with its stem, and a forest with separate Full, Reduced and impostor batches.
Never infer tissue from green colour.

Validate before activation for mapped and fetched products. Refuse these eight cases:

1. a rigid target;
2. a second binding for the same batch;
3. a missing product or one of the wrong kind;
4. sRGB data;
5. an atlas whose dimensions differ from the crown's colour atlas;
6. a map or atlas on a batch whose transmission amount is zero, where it could show nothing;
7. a crown amount or colour that is not finite within [0,1];
8. a planting that uses a map or a crown value on one detail level while an alternative level
   passes no light. Black in the map marks opaque parts.

Name the batch, map and reason on setup or publication failure, retaining the last good set.
A scene that sets only placement amounts loads and draws as it does today. Expose through
public diagnostics the active publication, batch, representation, amount, resolved map or
off, and submitted forward draws by view. Distinguish a resident but culled batch from a
drawn one. Advance on submission, retain on discard and rebuild from the accepted
configuration after device replacement.

### One closure lights every leaf

The map acts in the surface step and nowhere else. For a sampled fraction `m`, with `p` its
largest channel:

```text
amount = batch amount * p
colour = batch colour * m / p      (amount zero where p is zero)
```

The far side then returns light in proportion to `m`, the near side gives up `p` of the
amount, and black tissue is the ordinary opaque surface. The light step reads the two values
from the surface as it does for any thin surface.

- **A placement value and a map multiply**, as a base colour and its texture do and as glTF's
  diffuse transmission factor and texture do. There is one far-side term, so no light is added
  twice. A `cooked_surface` hook sees and may change the batch's values before the map
  multiplies them, as it does for base colour. An omitted map is a fraction of one.
- **Crowns compose the closure too.** Main and mirror impostor pipelines build from the scene
  source without it today, and the impostor's material copies record zero without setting
  transmission. Compose it by the exported `compose_translucent` when a crown batch passes
  light, and give the crown's material its own amount and colour, zero for a crown without
  them. The light step already turns a reconstructed normal to the eye's side.
- **Every light reaches the leaf.** The closure passes the Sun under its visibility and the
  cloud's shadow, lamps, and the indirect query at the reversed normal. With the Sun off,
  sky light still comes through a leaf.
- **The lit side gives up what it passes on.** The closure scales the near side's diffuse light
  by one minus the amount. LIGHTING WP3's review measured sunlit leaves at about 0.7 times
  their brightness at an amount of 0.40. Do not compensate in the shader, which would return
  more light than arrives. Choose a plant's amount and base colour together, and say so where
  games read about the call. Do it for the proving ground's plants, so front-lit crowns keep
  the reference's freshness.
- **No view-angle weight.** The earlier design brightened a leaf seen against the Sun by
  `0.25 + 0.75 max(0, -V·L)²`. It is dropped. Such a lobe would change every thin surface and
  belongs to LIGHTING.

The work stays in `thrum-asset-gpu`. Leave the closure in `synthetic/translucent.rs` and the
forward light step to LIGHTING, and use the existing material hook point for the map.
COOKED-DRAW keeps `CookedMaterial`, `CookedSurface` and the factor hook unchanged,
CONTENT-LOOP supplies ordinary texture leases and ATMOSPHERE needs no new light input.
Preserve alpha rejection, depth, motion and caster silhouettes. Keep the WP12 reload
transaction intact, including failed promotion.

### Forest cost and proof

Resolve and upload once per distinct map per publication under the existing budget.
A 1024² RGBA8 map costs 4 MiB before mips, about 5.33 MiB with a full chain. Count actual
formats and alignment. Bind per batch with no new instance bytes, held writes, draw splits,
passes or readbacks. Omitted maps cost no extra texture reads or residency, and a scene with
no transmission composes no closure text. Budget one filtered read per participating mesh
fragment and up to three loads per crown fragment including overdraw, overlap and mirrors.
At a million shaded mesh fragments that is a million filtered reads per view per frame.
The closure also searches the Sun's shadow a second time on a fragment lit from behind.
`LIGHTING` WP18 (plan) sets out to skip the side that can't use the
answer. Record whether that had landed. Check reflected binding counts against
the portable sampled texture limit with clouds and shadows active. Use the same portable
math on both targets unless a registry-selected alternative wins at equal look.

For each target take T2 fixed pairs at locked exposure, pose and tick:

- **Same closure.** Give foliage a map of one flat fraction, and a rigid placement the amount
  and colour that fraction works out to, with every other material value, the light and the pose
  the same, as WP12's rigid comparison does. Solid and cutout draws match the rigid one within output rounding in main and
  mirror with the Sun behind, the Sun in front and direct Sun off. A generated crown whose
  atlas is one flat card, seen square on, matches within its atlas's 8-bit rounding.
- **The map's pattern.** On a generated blade lit from behind, keep albedo flat and swap only
  the map's vein and blade regions, then change its hue. The added light, on minus off, follows
  both. A black stem, adjacent bark and rigid stone don't change.
- **The Sun's part.** Occlude the blade with a branch, then separately move a cloud's shadow
  across it. Each weakens the added light. With direct Sun off, what is left is the sky's, which
  the same-closure pair already checks. With the Sun in front the lit blade is darker than with
  transmission off, by the share the closure takes.

Repeat the pattern pair with the promoted WP12 base hook, then a failed reload. Check the same planting in main and
mirror on unbanded, Full and Reduced solid and cutout draws, both transition contributors
and an impostor with distinguishable tiles. Use fixed tier controls to isolate overlap.
Extend the small Metal cooked-view case for actual submitted pixels. Keep binding and
diagnostic state tests device-free. LIGHTING WP3 already proves the closure's lamp and
indirect terms, so don't prove them again here.

Repeat WP5's held ridge views and walk with a populated transmission set, omitted and
enabled against a pre-change baseline, capture off. Match population, route, viewport,
weather and wind. Include a dense cutout crossing and the basin reflection. Record build,
revision, host load, per-tier and per-view draws, instances, triangles, overlap, overdraw,
resident and upload bytes, CPU preparation, foliage and shadow GPU costs and whole-frame
time. Use the canopy tripwire under load. Keep the verifier and receipts in the WP15
working folder.

## Ground contact for shared instances (WP16–WP18)

Seen along the soil, a pitched twig rests at its authored support and separate slivers
sit on both sides of a fold. Seen from above they retain their layout through a change
of detail and an edited bank. This extends the existing yaw-only FoliageInstance path
for stationary solid and cutout geometry. Ordinary plants, wind and far crowns keep
their existing behaviour. Game placement and art stay with their owners. Use independent
generated fixtures only. Private reports and material stay local, outside qualification
and source control.

### Try the calls (WP16)

Before shipping, write two small Rust clients against a trial public surface. One places
a tilted twig, edits the bank and reads its contact without a device. The other repeats
a litter cluster, reverses input order and queries an incomplete then complete footprint.
Use [TERRAIN WP5](../TERRAIN/DESIGN.md#the-drawn-ground-wp5). Return interface problems
to planning before WP17. No caller should unpack GPU buffers or reconstruct page choice.

Offer an opt-in batch beside unchanged yaw literals. Use stable site ID, world root in
metres, positive uniform scale and finite unit quaternion (xyzw, local to world, canonical
sign). Replace the yaw component with that full rotation, preserving the existing clockwise
yaw convention for converted calls. Compose site after local piece transform. Retain the
source pose separately and resolve afresh from it. Reject conflicting rotations, invalid
quaternions, invalid scale, duplicate IDs within their scope, missing geometry and nonfinite
supports before replacing a good batch. A rigid object names a local support on its mesh.
A scatter declares each independent piece by stable local ID, shared mesh and local pose.
Use the same piece IDs and support semantics across authored geometry tiers. Resolve both
members during overlap. Require stationary geometry, with no wind displacement at contact.

### One vertical correction per independent piece (WP17)

For rigid geometry transform the support by the authored pose, sample the selected face
at its world x/z and add ground y minus support y to the whole instance. Preserve rotation,
scale and horizontal location. The author chooses a viable support. A single contact
cannot guarantee clearance for an arbitrarily oriented rigid body.

For scatter take the maximum of ground y minus piece y over each piece's entire projected
mesh, allowing negative corrections for high pieces. Use actual indexed triangles of
the bound tier. Clip each transformed face against overlapping terrain triangles in x/z,
carrying piece y at the clipped vertices. The difference is affine on each intersection,
so the maximum occurs at a vertex, including edge intersections and terrain peaks inside
a face. Clip in piece barycentric space to retain vertical faces. Break equal maxima by
stable face and vertex order. Translate just that piece by the maximum. This gives contact
and no penetration with the authored orientation intact. Use geometric surfaces, including
the backing of a cutout. Document that authors must trim transparent margins at supports.
A single fitted plane or root correction cannot do this. On a flat tile two pieces starting
at +3 and −2 cm need −3 and +2 cm respectively. A level strip crossing a 4 cm ridge with
both ends on flat ground needs +4 cm even though endpoint samples give zero.

Keep shared cooked geometry per distinct piece product. Group instances across sites by
cell, product, material and tier. Keep compact transforms and offsets, never a site mesh.
Use WP5 spatial groups with conservative vertical page ranges before resolution, then
correct placement, normals, bounds, view and Sun lists together. Ground casters against
the receiving view's selection, including Sun-only support. Bind the appropriate selection
for a mirror. Invalidate C07 on changed contact, topology, tier or return after absence.
Commit with the draw, restoring prior buffers after discard. Key reuse by site and piece
pose, product, tier and all intersected page and edge keys. Index dependants by covered
pages including neighbours beyond the root. Resolve changed candidates ahead of handoff.
Retain the complete previous selection until ready where possible. Suppress incomplete
sites as a unit under TERRAIN's missing coverage rule. Release leases after last use.

Expose CPU results by selection, view, site, piece and tier, including authored and
resolved transforms, world contact and supporting face, required and resident page keys,
product keys and missing or outside reason. Distinguish predicted placement, culled,
pending and last submitted state with submission identity. Allow headless replay of a
submitted selection and enumeration independent of visibility. No GPU wait or readback
to advance. Receipt generation for qualification is opt-in.

### Edge crossing and forest cost (WP18)

Generate a bank with a ridge, hollow and stitched tile edge. Repeat an asymmetric twig
with off-centre support and four separately posed strips, including the flat and ridge
controls above, a diagonal crossing and an edge intersection maximum. Vary site scale
and all rotation axes. Put one cluster across the seam with its root on the unchanged
side. Raise and lower the neighbour under the same IDs. Force a real surface change
in both detail directions and a separate plant tier change. Compare every piece to an
independent exhaustive triangle overlay on CPU, including shared corners, vertical
faces and reversed order. State the world-space rounding tolerance from input and
transform precision, small enough to reject an injected 1 cm gap or burial. Reject
stale pages, a fitted plane, root-only and vertex-only controls. Compare actual submitted
draw inputs and decoded page geometry to headless evidence, including culled and Sun-only
cases, discard, missing neighbour, slot reuse and return. Check main, mirror and shadow.
Take T2 fixed grazing and overhead pairs before and after the edit, and realtime traversals
both ways on Mac Metal and hardware Chrome. Frame individual contacts at full resolution.

Use WP5's full and reduced forest routes and counts. Include four-piece sites throughout
the near cover. At 126,041 such sites even one tier has 504,164 offsets, about 2 MB at
four bytes each before transforms, keys, bounds and view copies. Charge those separately.
Preparation scales with changed candidate pieces and overlapping face pairs. Cache rest
geometry and cell indices, reuse scratch, update only dirty ranges. No global rescan on
a local edit. On each target compare the same shared placements with fixed precomputed
transforms against contact enabled, capture off, for bind, held, walking, edit, eviction
and return. Keep visible workloads matched on unchanged ground. Report candidate and
resolved counts, clipped pairs, CPU time and tails, peak scratch, resident CPU and GPU
bytes by owner, uploads, draws, submitted pieces, GPU spans, waits, frame times and load.
Prove fixed unique mesh bytes as sites multiply, zero settled contact work and writes,
bounded edit scope and portable binding fit. Apply the canopy collapse tripwire against
matched fixed placements. Use registry selection and measured equal-look wins for any
native acceleration. Keep timing records separate from visual captures.

## Stem and petal tint (WP10)

CONTENT-LOOP WP20 accepts extra attributes without selecting them. WP21 and VEGETATION
WP6–7 already cover independent collar and branch weights on tiled UVs. WP22 and WP8
handle tangent frames. None carries vertex colour. Request a separate CONTENT-LOOP delivery
before releasing this consumer. No shared format change is approved here.

Request optional glTF COLOR_0 with linear RGB or RGBA (float or normalized unsigned byte
or short), preserving corner differences through welding, remaps, both index paths and
detail meshes. Include selection in cook identity and validate type, count, finite range
and stream length on import and reopen. Check mapped and fetched products, malformed
inputs and legacy absence. Keep the stream independent of _WIND and tangents.

Use perspective-interpolated linear RGB to multiply the existing linear base colour
once before lighting. Default to white. Keep the existing coverage decision in colour
and Sun passes. Share immutable data per mesh, with no absent stream cost or per-frame
upload. Compare a single white page shared by stem and petals with swapped vertex tints,
an untinted legacy mesh and independently swapped wind weights.

## External bank inputs (WP6–WP8)

On the close walk a change of Sun direction should pick out the opposite edges of bark furrows and
mineral ridges. Two branches sharing one patch of colour should flex differently without opening a
joint. Keep the WP1 Mount Shann bar for both. This extends the existing design after reading the
[render rules](../../design/CONTRACTS.md#c08-light-materials-and-transport--v3-with-e1-and-v4), the cooker and the foliage draw at `bf79042d6`.

### From a project to a family

WP6 tries the proposed inputs with two small public consumer programs and independent procedural
glTF triangle fixtures. One binds a mask fern and a tree with full and reduced meshes, the other
an inert cobble. Use test doubles for unavailable products only in this trial. Send friction back to
planning before settling provider work. WP7 and WP8 replace the doubles with real cooks and draws.
Publish reproducible source-to-binding examples for GAME-SDK WP71–72.
The SDK owns catalog composition and the project's converter owns source provenance, string mapping
and collision checks. Preserve the supplied u64, root, yaw, scale and derived phase through reorder,
material edits and family replacement. Replace changed resources together on one publication boundary,
invalidate incompatible motion history and retain the prior ready family on a failed edit.

Keep existing constructors, struct literals, products and defaults usable. Offer additive binding choices
per mesh material, independent of each other. Keep colour and cutout separate (coverage mips and 0.5
in colour and Sun depth). Keep ordinary unmapped meshes, the world-projected rock detail of
[COOKED-DRAW WP2](../COOKED-DRAW/DESIGN.md) and object-space crown atlases unchanged.
No automatic material import, extra ID scheme, skinning or adjustable cutoff.

### Deliveries requested from other owners

These are prerequisites to agree with the providers before building the consumers. No new shared
format is approved here.

- **CONTENT-LOOP** owns `thrum-cook` and the validated cooked delivery. Request independent opt-ins
  for wind and signed tangents. Carry each requested attribute on every participating primitive through
  node flattening, weld keys, vertex and meshlet reorder, portable indices and each supplied detail mesh.
  Split coincident vertices differing only in either attribute. Include choices, source buffers and method
  version in cook identity. Check counts, types, finite values, decoded ranges and stream lengths before
  publication. Name the source, primitive and attribute on refusal. Reopen on mapped and fetched paths.
  Require provider round trips on otherwise identical corners with different weights or signs, including
  a reflected nonuniform node, corrupt streams and legacy meshes. Bind separate linear mipmapped normal
  textures through the existing target recipes. Leave unrequested attributes ignored.
- **COOKED-DRAW** owns the shared cooked placement evaluator and inert rock draw. Request a distinct
  UV0 normal mode usable by foliage too, with signed basis input and a reported support result.
  Keep projected and UV0 modes exclusive on one material. Agree the declared method, validation and
  evaluator with the render-spec owner before enabling that profile. The existing R0 refusal stands.
  **GAME-SDK** should expose both selections and diagnostics through its family and placement bindings
  and replay the examples from an outside project. Engine proof here uses public paths in the proving ground.

### Wind at a vertex (WP7)

Select exactly one source per living mesh. Keep the base-level linear RG mask or read a glTF
`_WIND` FLOAT VEC2 pair (bend, tip), each in [0,1], independent of UV and colour. Refuse missing
or conflicting selections and nonzero weights at declared root anchors. Require matching weights at
duplicated attachment points within each representation and compatible coarse bend across levels.
Pass one pair into the existing displacement function for current and previous poses, using each
pose's own committed wind and time. Main, reflected and Sun geometry share the current pose, bounds
and cutout. Retain the same phase and pivot through overlap, fading tip motion into coarse crown sway.
At 8 m/s along X with phase and local phase offset zero, the current shader at time zero gives
horizontal displacements (0,0), (0.288,0) and (0,0.112) m for zero, bend-only and tip-only weights.
One UV lookup cannot distinguish these. Check in motion too since local phase alone can fake variation.

### Relief under a moving Sun (WP8)

Use author-supplied glTF FLOAT VEC4 TANGENT from a MikkTSpace bake on the final triangles, NORMAL
and TEXCOORD_0. Preserve chart splits. Reject missing inputs, singular transforms, collapsed UV
triangles, zero or parallel frames and signs other than ±1 for mapped content. With linear node
transform A, normalize inverse-transpose N, transform T.xyz by A and orthogonalize against N.
Multiply T.w by sign(det A) once, alongside the cooker's mirrored winding repair. Rotate the frame
with the instance. For bending geometry transport the frame with the local deformation (for example
by mapping rest triangle edges to posed edges), retaining authored orientation and a stable rest
frame for collapsed poses. Reorthogonalize after interpolation. B = sign × cross(N,T). Mirroring U
reverses T and sign together, leaving B unchanged. Ignoring either sign inverts green relief.

Sample the material's own linear RGB at UV0 with footprint mips. Decode 2 RGB − 1, positive X along
T, green toward increasing V, blue outward. Normalize the resulting T,B,N combination and use it in
direct and reflected material lighting with existing face handling and geometric shadow bias.
Fade unresolved detail toward the unperturbed normal. A flat map preserves it. Keep degenerate
samples safe. An absent map skips the basis. Only an explicitly allowed unsupported recipe may
omit requested relief, reporting material, target and reason. Both proof targets must show relief.
World projection loses the painted chart and generating a different basis can move a baked highlight.

### Cost and proof

Share immutable optional streams once per mesh across instances (float inputs cost 8 and 16 bytes
per vertex before packing). Reuse staged batches. Wind replaces a vertex texture fetch in each
geometry pass. Relief adds a frame and one filtered sample per covered lit fragment, none in Sun
depth. No per-frame recook, CPU vertex deformation, unchanged stream uploads or GPU readback to
advance a frame. Keep the portable route on both targets. Compare capture-off pairs under load
using WP1's whole-frame collapse rule with the matched control as off. WP7 compares vertex and
equivalent mask weights on a representable control mesh, WP8 mapped and unmapped on the same
planting and rocks. Keep the shared-UV tree in the visual trial. Record target build, publication,
viewport, camera, light, wind, instance and transition counts, resident mesh and texture bytes,
upload bytes, host load, forward, shadow and whole-frame times for held close and crossover views.
Use the same builds for T2 fixed and realtime review. Keep one-off drivers and receipts in evidence.

## Visibility and history

For the main camera and each requested reflected camera, test cells and instances against that view's frustum, select detail by projected size, and choose atlas neighbours from the eye direction in the planted tree's local frame. Opt into the existing secondary draw and caster paths. A reflected tree has the same placement and current deformation as its direct counterpart even when only the reflected view selects it. For each requested Sun cascade select casters against its own caster volume and use the direction to the Sun for an impostor caster. Expand both cell and instance bounds to contain the admitted wind displacement, including at the shadow edge.

WP2 uses a quiet, level basin in the vegetation proving ground for its pool view on Mac Metal and hardware Chrome. Give the mapped water one basin at a fixed level, enable scene mirrors with one active slot available, and frame a clear patch of open water from above the bank. Place an asymmetric far crown outside the main frustum where its reflection falls on that patch. For the inspected frame, identify the slot and level in the water report's `submitted_mirrors` and compare the crown on the water with the same tree drawn from that reflected eye at the same wind sample. [Water basin fixture](../../../examples/water/tests/support/mirrors.rs)

For C07 motion, use the sample belonging to the image that view retained. Preserve its transforms, wind parameters, time, family pin and representation identity so the evaluator can recover the same material point. A skipped acquisition leaves that sample in place while the world advances. Pass the corresponding current and retained points to V2, or signal invalid correspondence when the prior point cannot be recovered. At a geometry-to-impostor exchange, newly visible coverage without a corresponding material point is invalid for reconstruction. [C07 render scene, views and temporal data](../../design/CONTRACTS.md#c07-render-scene-views-and-temporal-data--v2-with-p4v3v4).

## A continuous forest floor (WP4)

**Dropped by the owner on 22 December 2026.** The external valley makes its own ground cover. Kept as the record of the design.

WP2's ground cover is one stored instance per plant at metre spacing, which is right for ferns and leaves the
ground between them bare. SHOWCASE WP15 took the spacing to 0.8 m, 33,259 plants, and the floor still read as two
forms standing on soil ([run record](../../../.orchestrate/evidence/SHOWCASE/WP15/run.md)). A carpet needs tens of plants a square metre near the eye
and nothing at a hundred metres, so it cannot be a stored list for the valley.

- **Cover is derived where the view is.** For the main view, derive cover for the cells within a cover radius of
  the eye from the scene's stable world seed, the same derivation on every device, and let a cell go when it
  leaves. Nothing is stored for the valley beyond the seed, the mask and the mix. A plant has the same position,
  form, size, turn and wind phase each time its cell comes back.
- **Density falls with distance, one plant at a time.** Each candidate carries a stable rank in [0, 1). It is drawn
  while its rank is under the density at its distance from the eye, which falls from the full density underfoot to
  zero at the cover radius. A plant leaving sinks into the ground over a band of distance, and a plant arriving
  rises, so no row, cell edge or ring shows and nothing pops. Past the radius TERRAIN's ground carries the floor,
  which is why FOREST-ASSETS WP7 authors the plants and the ground materials to one palette.
- **The scene chooses the mix.** For each of TERRAIN's ground classes the scene gives the forms that grow on it
  and their full densities, starting from the ground kit's descriptor. TERRAIN's planting weight scales the
  density and the scene's exclusion bands clear it, as for trees. Roots sit on TERRAIN's height surface and lean
  part-way to its normal.
- **Ferns and shrubs stay planted.** WP2's stored ground cover keeps its identities and its place in the
  selection, for the large forms a viewer could recognise. The carpet is the small forms between them.
- **Wind, light and history.** The carpet samples the same committed wind and the same mask convention, with roots
  held. It receives the Sun's shadows and the mist as the trees do. It casts into the nearest cascade only, and
  is left out of reflected views, because a pool's mirror shows the far bank's trees and not its grass. Each is a
  stated omission in the cost record. For C07 a plant keeps its motion while drawn and signals invalid
  correspondence on the submission it arrives.
- **Cost is counted before it is tuned.** The repeated work is one derivation a cell as cells come into range and
  one instanced draw a form and cell each frame, with the cutout's overdraw. Derivation must not show as a hitch
  on the walk. Chrome uses the same portable instanced path; a native specialisation earns its place by a measured
  equal-look win, as for the crowns.

Build and judge it in the proving ground's forest on TERRAIN WP3's valley with FOREST-ASSETS WP7's kit, walking
from the bank up through the stand and standing still in a crosswind. The reference is Red Dead Redemption 2's
forest floor in Tall Trees and on the Mount Shann approach: grass, fern, seedlings and litter running unbroken
under the trunks, thinning to bare needles in deep shade, with no line where it stops.

Extend the canopy cost checker with a `cover` record on both targets: the walking view on the bank and the view
down the slope from the climb, each with cover on and off, the cells and plants drawn, the cutout overdraw, the
slowest cell derivation and the worst frame while cells arrive. The tripwire is the one
[canopy cost](#canopy-cost) already uses.

## Staging plants each frame (WP5)

The code review of 12 December found (AS1-1, also filed as PERF2-2 and AS2-5) that the two stage paths in
`crates/thrum-asset-gpu/src/draw/foliage.rs` and `draw/foliage/impostor.rs` redo fixed work for every plant, in
every view, every frame: each plant's model matrix is derived again from its root, scale and turn in f64, the
working lists are allocated afresh, and the whole admitted list is written to the GPU even when it equals what
the buffer already holds. It reaches every impostor batch and every geometry batch with a detail band.
The valley ground-cover removal changed several costs together under load.
Measure admission separately. A player can turn away from the trail and walk into dense
near cover anywhere in the resident stand.

- **Prepare once.** Keep each entry's matrix, phase, scale, pivot and rest bounds at bind.
  Index conservative spatial groups within large batches so even one spread-out batch
  can skip remote sites. Bound all member sizes, wind displacement and the widest retained
  band. Use the existing CPU selection on both targets. A cache keyed only by the camera
  would miss the moving case. A GPU compaction pass would still scan its input and need
  to preserve submitted history and order.
- **Visit candidates only.** Query separately for the main and reflected eyes and retain
  Sun-only candidates even behind the eye. Reject a group only when no member can contribute
  under the existing view, band and caster rules. Where a caster volume is unavailable
  at staging, retain possible casters. Descend on uncertain bounds, including WP11's depth
  guard. Apply exact tests at leaves. Restore original entry order within visible and
  Sun-only lists and keep boxes aligned. Preserve unbanded cell behaviour and bypass.
- **Reuse submitted selections.** Track active entries sparsely per view and tier. Advance
  exits and history flags without clearing or copying stand-sized arrays. Commit history
  only on submission. Once stable, reuse lists, counts and buffer state without even a
  per-entry equality scan. Invalidate affected results on changed view or slot, extent,
  wind envelope, Sun, culling mode, history reset or publication. Keep the small time
  sample independent. Discarded work must leave the next draw with matching buffer data.
  Bind or evict the index with its resident batch. GAME-SDK WP84 owns streaming policy.
  No CONTENT-LOOP format or COOKED-DRAW interface change is needed.
- **A buffer is written when its contents change, and only then.** The instance data of a view depend on that
  view's admitted plants and their order, each plant's history flag and, for a far crown, the atlas views chosen
  from the eye. The Sun caster instances of a far crown depend on the admitted casters and the direction to the
  Sun. A frame whose staged data equal what the buffer holds writes nothing; the small wind and time sample is
  still written each frame. A skipped write must never leave a buffer that differs from what the frame staged.
- **Counted, then changed.** `FoliageDraws` gains the staging counts for the frame: plants tested, placements
  derived, instance buffer writes and instance bytes written, and the processor time the stage paths took. The
  canopy cost checker gains a `staging` record of them, taken on the unchanged code first.

### Forest cost and controls

Generate at least 126,041 sites across at least 355,630 tier entries, split below the
65,536 per-batch limit. A full pass over two views alone would touch 711,260 entries
at that scale, before separate caster work. Charge storage per entry even where tiers
share a site. Report bind time, index and prepared bytes, peak scratch and GPU buffer
bytes. Bound recurring work by groups visited, candidate entries, prior active entries
that leave and output size. A wide view or Sun may legitimately select the stand.

Keep identical local entries in both arms, including a large batch spanning many cells,
a casting tree with a mirror-only neighbour and noncasting near cover. In the full arm
add distant, wholly rejectable noncasting cover to those same batches. Hold until
history settles, walk across cell and band boundaries, turn off trail to reveal previously
hidden close cover, then retrace and hold. Pin poses, ticks, extent and lighting across
runs. Compare ordered IDs, tiers, history flags, atlas data and caster boxes per frame
against a separate exhaustive replay. Check dropped submission and re-entry on CPU.

For both arms before and after, use the same capture-off runs as the ridge protocol on
each target. Count groups, distinct entries and total entry visits by view and Sun,
including history maintenance and buffer comparisons. Record staging CPU time, host
drain and frame CPU time, instance counts, writes, bytes, whole-frame time and load.
Separate downstream cascade draws from admission. Keep the exhaustive oracle outside
timing. Apply the canopy collapse tripwire to matched runs. The private observations
are diagnostic only. Use independent generated data and routes throughout. Keep private
inputs and records local and outside qualification and source control.

## Canopy cost

Keep placement and family data resident. Per requested view, cull candidate cells, test instances in admitted cells and batch visible instances by material and detail. Repeat selection and deformation for the requested caster passes. Each visible far crown pays for its blended atlas samples per covered pixel. Only instances in the transition band submit both representations. Static placement data and atlases are shared across views. Record visible cells and instances, draws by view and shadow pass, shaded coverage including masked overdraw, instances drawn twice in transition and resident atlas bytes.

WP1 seats the FOREST-ASSETS WP4 close spruce and WP5 shoulder fir at the existing rooted placements in staggered rows. Inspect their silhouettes together against the rear crowns and the shadowed floor. Freeze the accepted fixture and prepare both builds before reserving the timing window.

On Mac Metal and hardware Chrome, run capture-off geometry, cutout and off arms at the same placements, viewport, camera, wind and light. Probe coverage separately for geometry and cutouts. Retain the reservation result with the measurements. The stand checker matches cost receipts to visual receipts and the accepted WP5 walking publication for that target by source revision, target binary or instantiated Wasm hash, cooked publication and digest of the compiled plantings with their crown assignments.

Each fixed take, realtime take and enabled timing arm records the crown representation (geometry or cutout) from the prepared scene that rendered it. For each target, the checker compares the selected timing arm’s representation with the receipts for every take accepted in that target’s visual inspection (WP1.1 on Mac, WP1.2 on Chrome). A missing receipt, a missing representation or a mismatch fails WP1.3. Cutout unique-pixel coverage must be 0.80–1.25 times geometry coverage, and the selected median whole-frame GPU span must be at most the greater of 1000/30 ms and three times the off median.

WP2 measures from inside the stand, across the detail transition and at the ridge looking along layers of crowns, and at the same basin camera used for the crown comparison. Keep the basin mirror submitted in both timing runs and attribute reflected foliage draws to its slot in the vegetation-enabled run. WP2 extends the checker to the four route views.

On both targets, pair the selected and vegetation-disabled whole frames, record foliage and shadow costs, host load and workload counts, and identify the chosen representation. A missing measurement or a performance collapse under the project's timing policy fails the tripwire. SHOWCASE WP17 owns final display-refresh qualification. Chrome has a portable instanced path. A registry-selected native specialization earns selection by a measured equal-look win.

WP1's close-range reference is the on-foot approach to Mount Shann in Red Dead Redemption 2. Compare the branches, rooted trunks and shadows together at walking distance in low light. WP2 keeps Horizon Forbidden West's trail-to-skyline reference for the slow approach, reverse retreat, orbit and view from above. [Evening walk up to Mount Shann](https://www.youtube.com/watch?v=Du84P1o9l4o).

Epic documents the pixel cost of blending impostor views and the trade with card overdraw. Its experimental virtualized foliage uses assemblies, voxels and skinning. The forest starts with portable instances and measured geometry/impostor crossover on both devices. These sources inform the comparison and supply no runtime dependency. [Impostor Baker](https://dev.epicgames.com/documentation/en-us/unreal-engine/impostor-baker-plugin-in-unreal-engine), [Nanite Foliage](https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage).

## Pinning a windblown plant (WP22)

Track 15 D4 follows T2-CAPTURE WP6 and TERRAIN WP6. Pin the authored instance and its submitted
record, without forcing a cell to stay resident or overriding detail selection. Join the winning
post-wind, post-cutout primitive to its cell generation, wind sample, ground selection, surface,
normal, chosen detail and instance allocation with bytes. Preserve both draws during a detail blend.
Report per-view cell and instance decisions from the existing lists. Overlap two swaying plants,
occlude the pinned one and switch detail. Verify the winner and distinguish hidden, evicted and removed
on reuse of a slot. Keep the original record readable for the pin's bounded lifetime. No external
bank input, new wind format or change to WP20.
Use the [observation rules](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages).

## Fast foliage material and caster GPU checks (WP23)

Two Metal device cases in `crates/thrum-asset-gpu/tests/cooked_view_gpu/` fail intermittently or hit
Nextest's 60 s `gpu-tests` guard when `main` runs `gpu-tests` beside active builders:

1. `cooked_view_gpu::material_reload::a_hook_that_writes_non_finite_factors_draws_the_placement_material_on_each_path_with_translucent_closure_gpu`
   (named `..._on_each_path` before `LIGHTING` WP3, `b2e6fb7b5`, prepended
   `translucent_closure::verify()`) failed in `gpu-tests` on `a2292c9c5` (`49.27 s`, before
   `LIGHTING` WP3 merged; also stopped at 60 s on `366830cf1` attempt 1), `700ef0ce1` (`58.35 s`)
   and `76061d869` (`41.75 s`) on 22 December, passing on each isolated rerun (`12.32–23.91 s`).
   Every failure panicked at `crates/thrum-test-support/src/wait.rs:22` with
   `"wp12 windy promote: not reached within 12s"` — the 12 s promotion wait at
   `crates/thrum-asset-gpu/tests/cooked_view_gpu/foliage_material.rs:1152` inside WP12's
   `check_windy_patterned_cutout`. Because `.config/device-tests.tsv` ratchets the workspace
   device-test count downward, `CREATOR` WP7 (`material_occlusion`), `VEGETATION` WP12
   (`foliage_material`) and `LIGHTING` WP3 (`translucent_closure`) were all stacked onto the
   original non-finite-factors case: one `#[test]` opens five Metal devices, cooks three scratch
   stores, builds 21 full `FrameHost`s (five in `foliage_material` with `DualProbe`'s
   `SecondaryViewSlot`, plus 11 in `material_occlusion`, two of which duplicate the dry `plain`
   and `mapped` renders) and runs 15 `MaterialReload` requests before reaching
   `check_windy_patterned_cutout`, where `scene.sun_shadows = true` and an unused
   `SecondaryViewSlot` double the shadowed `TINT_HOOK` reload to four full scene shader modules
   and four pipelines while the `wait::until` loop spins every millisecond submitting full
   multi-pass frames and synchronous staging-buffer texture readbacks (`motion_pixels`) even on
   frames that have not promoted yet.
2. `cooked_view_gpu::foliage_casters::wind_expanded_selection_keeps_off_screen_shadows_and_edge_tips`
   (`crates/thrum-asset-gpu/tests/cooked_view_gpu/foliage_casters.rs` and `tier_dissolve.rs`,
   stacking WP2.3, WP21 and WP19 into one device entry) timed out at 60 s in seven of the eight
   surrounding 22 December `gpu-tests` runs (including 60 s serial-retry timeouts on `c34433ba0`
   and `366830cf1` that left `gpu-tests` unjudged with exit 75, and `58.37 s` on `76061d869`,
   taking `18.95–46.13 s` even alone) from the same structural cause: every pose, boundary-search
   step and tier weight calls `FrameHost::new` + `set_scene_contribution` from scratch (~80–110
   full shadowed renderer and cooked/foliage pipeline compilations in one test).

### Measure first and check real promotion in a game

Waiting on shader pipeline compilation is a hypothesis until measured. Before changing code,
measure both cases in the `[profile.test]` build `./dev gpu-tests` runs and with `--features
draw-probe` (so `DeviceSite` / `host.pipeline_creation_count()` counts every render and compute
pipeline created across threads), and record in `.orchestrate/evidence/VEGETATION/WP23/record.json`
(with a readable summary in `README.md`):

- `cases.material_reload` and `cases.foliage_casters`:
  - `before` (and `after` once fixed): `wall_s`, `processor_s` (user + system), `load`
    (concurrent Mac load), `pipelines_built` (`DeviceSite` pipeline creations under
    `--features draw-probe`), and `stages` (per-section / per-stage breakdown across device open,
    scratch store cooking, `FrameHost` and `SceneContribution` setup, `MaterialReload`
    `ReloadTiming` (`call`, `prepare`, `eligible`, `drawn`), and frame submission / readback /
    wait loops);
  - `pipelines_needed` (`int`) and `needed_configurations` (non-empty list naming the distinct
    pipeline configurations each case's claims actually require);
- `game_promotion_audit`:
  - `can_stall_in_game` (`bool`), `finding` (`str`) and, when `can_stall_in_game` is `true`,
    `engine_fix` (`str`): audit `crates/thrum-asset-gpu/src/material.rs`, `src/lib.rs` and
    `src/draw.rs` to determine whether a real `MaterialReload` promotion in a game can stall or
    fail to promote the same way (or compiles dead hooked variants for mesh/foliage paths a
    contribution never binds). On native Mac, `MaterialReload::request` spawns
    `"thrum-cooked-material"` without blocking frame submission and `CookedAssets::submitted`
    promotes on the first submitted frame with `Bound::has_meshes()` after `Candidate::resolved()`.
    If measurement or code audit exposes any real game promotion stall, deadlock or starvation,
    say so (`can_stall_in_game: true`) and fix `MaterialReload` / `CookedAssets` in the engine
    (keeping `material::tests` and `scripts/cooked_material_time.py cpu` green) rather than
    editing the test around it.

### Fixing the measured bottleneck while keeping every claim

Where `can_stall_in_game` is `false` and pipeline compilation plus unthrottled readback polling
are the measured bottleneck, eliminate the redundant compilations and wasted readbacks while
keeping every assertion intact:

- **Build only the pipeline configurations the claims require, and read back motion only on the
  frames that matter.** Keep `Direct` and `Indirect` capability masks distinct for `non_finite`,
  and keep `translucent_closure.rs`'s claims, which `LIGHTING` WP3.2's check selects. In
  `foliage_material`, avoid building three separate dual-view `FrameHost`s and running nine
  separate reloads for the still `Rigid`, `Solid` and `CutoutBanded` comparisons (for example by
  re-attaching contributions to one dual-view `FrameHost` or comparing non-overlapping placements
  under one reload per hook), drop the unused `SecondaryViewSlot` from
  `check_windy_patterned_cutout` (which never reads `mirror_out`), share one shadowed surface
  `FrameHost` across the unhooked and hooked windy checks where possible, and check
  `reload.take_outcomes()` right after `frame.submit(None)` (sleeping briefly while empty and
  calling `readback::texture` only on the promotion frame and the resumed frame) instead of
  allocating staging buffers and synchronously reading back textures every millisecond while
  `"thrum-cooked-material"` compiles. In `material_occlusion`, drop the duplicate dry `plain` and
  `mapped` renders at the bottom of the test and reuse one dry and one wet `FrameHost` (via
  `set_scene_contribution` or shared placements) rather than building 11 `FrameHost`s. In
  `foliage_casters` and `tier_dissolve`, drive dynamic camera poses, Sun directions and live
  `FoliageWind` (`FoliageWind::set`) on reused `FrameHost`s (including one shared `Bare`
  ground-only scene across poses), and where placement thresholds change at a fixed eye (as in
  `tier_dissolve`'s pixel-exact silhouette/dissolve checks), re-attach `CookedAssets` via
  `FrameHost::set_scene_contribution` on a reused `FrameHost` (capturing main and mirror on one
  host where helpful) rather than moving the eye or calling `FrameHost::new` ~80–110 times. Cut
  `--features draw-probe` `DeviceSite` `pipelines_built` to `<= 50%` of pre-fix in the
  `material_reload` case (when `can_stall_in_game` is `false`) and `<= 34%` of pre-fix in
  `foliage_casters`, with both cases finishing in `<= 25.0 s` wall time in the recorded proof.
- **No longer wait, retry or tier move, and no lost coverage.** Keep both exact test names and
  `.config/device-tests.tsv` rows (`device-tests` count unchanged, zero new test binaries, zero
  `.config/long-tests.txt` moves or `#[ignore]`, zero raised wait deadlines, `DRAWN_DEADLINE` or
  `.config/nextest.toml` timeouts or retries). Keep proving: (1) a hook writing runtime
  non-finite (`NaN` and `±inf`) factors draws the exact placement material on both
  `CookedDrawPath::Direct` and `CookedDrawPath::Indirect`; (2) `translucent_closure`'s opaque
  control, placement transmission and hook transmission (`LIGHTING` WP3.2); (3)
  `material_occlusion`'s dry and wet × Sun, ambient and combined lighting across plain, greyscale
  map, factor, hook and darkened-albedo control (`CREATOR` WP7); (4) `foliage_material`'s `Solid`
  and `CutoutBanded` parity with `Rigid` in main and mirror across dark+roughness `0.937`,
  specular roughness highlight and same-triangle world-height split, windy patterned-cutout
  depth/hole parity, colour change, promotion-frame C07 motion reset and resumed motion validity,
  and WP12's silent-failure refusal; and (5) `foliage_casters` and `tier_dissolve`'s WP2.3
  off-screen shadow, camera-edge bent tip and caster-edge bent shadow vs `Bypassed` and `Bare`,
  WP21's six 2 cm `clip.w` steps and three fixed-eye yaw turns, and WP19's five-weight
  `Full`/`Reduced` dissolve in main (with coverage replay and invariant shadow) and mirror,
  coarse-Sun impostor handoff, five-step terminal root-sink to `(0, 0)`, single
  `material_hook_point` and C07 arrival/rise/sink motion.
