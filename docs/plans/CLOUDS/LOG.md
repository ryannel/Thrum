# CLOUDS log

- 2026-12-11 WP43 review round 2 repair: the WP43.4 cost record is corrected, code unchanged (`534146681`). The contention claim is withdrawn. At stride two the accepted WP39 lighting costs about 53 ms of trace with the coarse levels: lighting 37.1 ms (sky-access taps 18.2, Sun-ward taps 13.2, erosion at the heaped sample 15.3 shared with the march), the march without lighting 16.1 ms. The coarse arm is 28–30 ms a frame cheaper than the formation walk; its brick fill is 1.18 ms mean and 5.98 ms peak.
  [Evidence](../../../.orchestrate/evidence/CLOUDS/WP43/WP43.4.md) · [Full entry](../../../.orchestrate/evidence/CLOUDS/WP43/log-detail-2026-12-11.md)

- 2026-12-11 WP43 review repair: sparse coarse levels (five levels, 100×50 m to 1600×800 m voxels, bricks resident only where formations reach, one filtered read a sample) replace the dense ones, under Chrome's 128 MiB binding (`72e29c5d9`). The `cloud heaped density reader` knob now reaches the shaders on every commit. Metal and Chrome takes keep the accepted WP39 banks, and Chrome matches Metal at 41 to 43 dB. Recorded, not fixed: a slightly different crown light at low Sun against the walk, and a fine grain on Chrome's low-Sun shaded bodies that the accepted build also shows.
  [Evidence](../../../.orchestrate/evidence/CLOUDS/WP43/README.md) · [Full entry](../../../.orchestrate/evidence/CLOUDS/WP43/log-detail-2026-12-11.md)

- 2026-11-23 M6 cooks the accepted twelve library volumes and eleven growth keys into
  two leased stacks, with model-derived footprints and a continuous column fallback.
  The example uses the same world state and density for the visible cloud and its
  Sun path. Metal and Chrome WebGPU checks cover the published products, drawn cloud,
  headless queries and shade-only profile. The paired 1440p record includes the
  refresh tripwires and the resource bytes for both Metal device profiles.
  [Builder evidence](../../../.orchestrate/evidence/CLOUDS/M6/README.md)

- 2026-11-15 Resumed M13 at `2b14b2b00` with all ten builder items passed.
  Stopped inherited job `20261115-205432-68753`, still waiting for the GPU, because
  its old integration helper holds a device lock across merges. Current integration
  uses the canonical merge directly; M13.10 cites the shared main-branch exact-images
  check, retaining the earlier target receipt as history. The two numerical fixes
  and their CPU-only scope remain documented in [the evidence](../../../.orchestrate/evidence/CLOUDS/M13.md).

- 2026-11-15 M13's rebase at `f0e05146` changes no cloud-model implementation or
  test. All ten item commands passed again, including 38/4 native comparisons and
  four Chrome sets of 481 records in 934.62 seconds. The fresh covered-content key is
  `5d0a42e74391bc3cf13989e264c11fd4d572afd3ec66347369ec95d79971ac7b`.
  Canonical integration then found unpublished APPLE-PRESENTATION M3 evidence links.
  Upstream now carries that repair. Its wording is kept during integration.

- 2026-11-15 M13 adds surface/datum and fog references, radiative cooling, visibility,
  Sun paths, medium coefficients and haze to the renderer-free model. All nine CPU
  and dependency commands passed on `db3d8514` on mac-metal. The saturated-overcast
  regression and exact shore-margin probes pass. [Evidence](../../../.orchestrate/evidence/CLOUDS/M13.md)
  and its receipt separate CPU correctness from visuals and performance, neither qualified.
  M13.10 passed at `4e8e9f27`: 38/4 native comparisons and 481 records in each of four
  Chrome sets, in 936.36 seconds. Its receipt retains the target artifact identities.
  All ten builder items have target evidence; canonical integration remains queued.

- 2026-11-15 The full milestone check passed all 15 automated commands on `e866a1d7`,
  including `./dev check`. M1.13 passed on `7e41bac7`: 38/4 native comparisons and 481
  records in each of four Chrome sets, in 960.25 seconds. Every builder item has target
  evidence. [Verification identities and diagnostics](../../../.orchestrate/evidence/CLOUDS/M1-final-verification.json)
  retain the binary, Wasm, cooked-root and check-log identities. No cloud visual or speed
  qualification follows from this CPU milestone.
- 2026-11-15 Canonical integration found duplicate handoff-link repairs; rebasing onto
  `0f8cdd18` kept the upstream CREATOR and CULLING versions. Cloud-model sources, optical
  references, M1 planner fields and the covered-content key are unchanged, and the exact
  baseline gate passed after rebase. The project gate must pass on the combined tree and
  canonical merge must report `MERGED` before completion is claimed.
- 2026-11-14 Earlier unchanged capture attempts failed separately: Chrome night linear
  differed only in tick/alpha identity (all 481 decoded frame hashes matched), then native
  route capture reported 90 readback-ring omissions. Neither attempt counts as a pass.
  The retained verification record distinguishes the measured facts from the browser
  work-slice inference and names the owned failed scratch and its release condition.

- 2026-11-14 M1 resumed against the planner's revised clear-column convention. Source
  `f188edfc` retains the weather's type/base and sets clear top=base; `0b097fab` explicitly
  checks every coverage-zero column. Temporal and spatial tests measure top, thickness,
  coverage and optical depth, include different type bases and clear/cloud transitions,
  and reject a switched cell in each quantity. The unchanged reviewer probe's top maxima
  are now 25.799/14.199/7.615 m at 4/2/1 seconds; [current evidence](../../../.orchestrate/evidence/CLOUDS/M1.md)
  retains its output. The older contradiction and blocked handoff below are historical.
- 2026-11-14 All 13 CPU/dependency item commands passed on `cb8f2aeb`, with full outputs
  under shared Git check key `212e9f1f636916305ff19efa`. Builder inspection found the ask
  proofs met as described in the current evidence. `./dev check-docs` passed after fixing
  broken links in two upstream handoffs to explicitly name their unmerged evidence paths.
  The initial GPU-queued check was cancelled before any capture so evidence could be
  finalised; replacement job `20261114-220907-79067` continues the baseline verification.
  No new baseline or full project-gate pass is claimed by this entry.

- 2026-11-14 M1 review follow-up: implemented bounded shape thresholding and edge-only detail
  erosion; revision evidence (`../../evidence/CLOUDS/M1-revision.md` on branch `build/clouds`) records CPU tests, Clippy
  and 252 fully removed edge samples among 891 positive uneroded probes. No visual claim.
  M1.4 remains open: the actual-top jumps reproduce and cannot converge to zero with both
  the designed fixed condensation base and M1.2's all-zero clear sentinel.
- 2026-11-14 Proposal for the planner: define top only where a column is cloudy, retaining
  clear zeros, and require thickness continuity through clear transitions; separately test
  top where defined, including a changing type-table base. This is a proposal, not an adopted
  interpretation or a change to the items. [Handoff](../../../.orchestrate/evidence/CLOUDS/M1-handoff.md).

- 2026-11-13 Owner, through the lead, when asked whether SEA and CLOUDS planning could start now: "On 2 use the
  fable planner like normal but you can bring that across when it makes sense." The lead's reading, recorded as
  an assumption in the plan: planning starts now, and this plan decides when the Broadsides Rust work is brought
  across, inside the port decision.
- 2026-11-13 Planned from the lead's task and [the brief](BRIEF.md): a design, a plan and a done-when file with
  twelve milestones. M1 needs nothing; M2 names `EFFECT-GRAPH:M2` and `ATMOSPHERE:M5`; M3 waits on
  `EFFECT-GRAPH:M3`; M6 names `CONTENT-LOOP:M1`; M9 waits on `APPLE-PRESENTATION:M3` and names `CREATOR:M1`; M10
  carries a check that fails until the owner's licence for the library is in this log; M11 waits on `SEA:M8`;
  M12 carries a check that fails until `APPLE-PRESENTATION`'s M7 and M8 are Done, since they are not planned yet.
- 2026-11-13 Planner's decisions on the four questions the brief left open. Cost account: 2D weather fields with
  a vertical profile, light from one summed Sun-path product plus a few local samples, a layer traced at one ray
  for sixteen render pixels and reconstructed over four frames; 17 to 42 texture reads a sky ray against
  Broadsides' 142 density evaluations. One march for both paths: a placed volume stands for one cell of the
  weather field, the weather map names its slot, and the two forms' weights sum to one. Sun direction: the
  environment identity's true Sun, which `ATMOSPHERE` M5 already lends. Opt-in looks: none is carried over by
  name; filtering density by the ray's footprint is kept as a mechanism, and the four-band base look is left.
- 2026-11-13 Planner's decisions the brief did not name. Shade comes first and alone (M2), so shadow-only is the
  first thing proved. Clouds light the world through `ATMOSPHERE`: an overlay in its reflection and diffuse
  products and one scale on its haze. The cloud layer ends at render extent, read as what the port decision's
  "no private upscaler" forbids. Below the lowest valid Sun elevation the ground takes a mean far optical depth,
  so an overcast sunset stays dark. Placed volumes are proved with stand-in shapes (M6) and the accepted library
  arrives late (M10), so the licence holds back as little as it can. Packages: `thrum-cloud-model` and
  `thrum-clouds`; the example is a selection in `examples/v1-game` and `examples/sea`.
- 2026-11-13 Planner's reproduction, in [the evidence folder](../../../.orchestrate/evidence/CLOUDS/design-proof/). Weather
  field: coverage takes cloudy columns from 0 to 100% with no step; column optical depth changes by at most 0.4
  a second of 41; births are Poisson in time, and a half-period birth jitter showed a peak of 4 at the
  generation period that a full-period jitter removed. Sun-path product at 80 m columns: ground shade within
  0.02 to 0.05 RMS in transmittance at 60° and 20° and 0.09 at 6°; inside cloud 0.06 to 0.08 alone and 0.02
  with three local samples over 120 m.
- 2026-11-13 Asks of other modules, settled as
  [seam rulings](../ARCHITECTURE.md#seam-rulings-for-clouds): `ATMOSPHERE` takes a GPU-written Sun-path field
  with a far value, lends aerial transport beyond 32 km, composes a sky overlay into its reflection and diffuse
  products and scales its solar in-scatter by one number; `examples/v1-game` and `examples/sea` gain a cloud
  selection that is off by default. All are built by this module's builder. No other module's design, plan or
  done-when item changed, and no contract's text changed.
- 2026-11-13 Not read for the design: the Red Dead Redemption 2 course notes (Bauer 2019), the 2015 and 2017
  Nubis talks, and the Broadsides cloud shaders. The Nubis decks were read as slide text; they carry no speaker
  notes.
- 2026-11-14 [Design review](../../../.orchestrate/evidence/CLOUDS/design-review.md): changes requested, four Must Fix findings
  and three suggestions. The lead's task: "Resolve its 4 Must Fix findings in the design and the plan. Its
  Suggestions are yours to take or leave; say which you took and why." The design, the plan, the done-when file
  and seam ruling 1 were revised. Reproduction:
  [revision_proof.py](../../../.orchestrate/evidence/CLOUDS/design-proof/revision_proof.py) with its output beside it.
- 2026-11-14 MF1, numeric gates. No timing figure decides an item, a milestone or the next one's start (brief
  decision 3). The ten cost items (M2.9, M3.9, M5.7, M6.8, M7.8, M8.8, M9.8, M10.7, M11.6, M12.5) were written
  again as paired records whose tripped wires each carry an investigation; `cloud_cost.py check` fails only on a
  scene that cannot be measured, an incomplete record or a tripped wire with no investigation. The stop in M3's
  note and the re-plan rule in the design are gone, and M12 was renamed.
- 2026-11-14 MF2, placed volumes. A placed cell's column in the field is its shape's own footprint, derived
  from the voxels by the model and given to the field like the type table; the dome of equal mean is gone. The
  volume form and a column form built from the same footprint are each bounded by the query at every point
  (proof part B). The design says which quantities are bounds and which averages. M1.6 was written again, M1.7
  is new (M1's later items moved down one), and M6.2, M6.3 and M7.6 were written again; GPU columns are held to
  the query at texel centres within a bound measured first.
- 2026-11-14 MF3, low Sun and the field's edge. The Sun-path product's columns follow the true Sun with their
  elevation floored at the profile's lowest (2 degrees), so the product is filled at every Sun elevation and
  nothing switches. Outside the field a receiver fades across a border to a far value, the mean transmittance
  of the outermost level's ground slice (proof part A). Ruling 1 carries the path direction, the border and
  the far value. M2.3, M2.5 and M5.5 were written again, and M2.4 is new (M2's later items moved down one), on a
  broken sky.
- 2026-11-14 MF4, shadow-only. The Sun's path and the overlay integrate a coarse density, the one function with
  the detail noise at its mean, in both profiles; the view march and its local light samples use the full
  density (proof part C: 0.001 RMS in transmittance over an 80 m column). M3.8 was written again on a sky the
  detail noise erodes, and records the difference between the two densities' Sun paths.
- 2026-11-14 Suggestions, all three taken. S1: the march reads a stacked volume no coarser than one texel a
  slab and holds its coordinate inside the slab (proof part D); M6.1 tests contrasting slabs at every level
  read; nothing is asked of the cooker. S2: cadences bound age in weather time, each part of the map is held to
  the model at the tick it was written (M2.2, M4.2), and a knob changes no query answer and no column the map
  holds (M9.7, M12.3). S3: M7.5's recordings run as long as whole lives need.
- 2026-11-14 Owner, through the lead: "You can fully use everything in broadsides. But we should make sure that it
  aligns with the approach we want. But yes, you can copy that code out and reuse as is if it's useful." Then: "We
  can fully reuse anything from broadsides, but it's there as a resource where it's useful, it shouldn't dictate
  design."
- 2026-11-14 Owner, through the lead, on clouds: "So in broadsides you will find both a procedural cloud setup as
  well as pre-baked clouds. The idea being that we could support both those two sky types as well as a hybrid as
  needed by the game being built." Then: "That's the approach we were going with in broadsides that might not be
  the right approach here. The agent should look at that work from first principles and figure out how to design
  the best possible atmospheric system for the thrum game engine. Maybe that's a flexible set of cloud
  capabilities built from what we did in broadsides, maybe it isn't, but it should start from first principles."
- 2026-11-14 Lead's reading, recorded as assumptions in the plan: the owner's last words govern; the design of
  13 November, the brief and the port decision are inputs to judge; Broadsides code, shaders and assets may be
  copied as is where the design finds them useful; Broadsides stays unmodified.
- 2026-11-14 Design judged again from first principles; the verdict on each inherited choice is in
  [the design](DESIGN.md#judged-from-first-principles). Kept, for reasons that do not rest on Broadsides: the
  weather field with its CPU query, the air frame, 2D fields with a profile, the Sun-path product, a placed
  volume as a cell of the field, light and shade through `ATMOSPHERE`, the layer ending at render extent, and all
  seven cues. The four Must Fix resolutions of the review stand.
- 2026-11-14 Changed: the two Broadsides paths and their hybrid are one medium whose sources are data, and
  shade, the visible sky, the world's light and shapes are capabilities a scene leaves out at no cost (new item
  M8.9; "shadow-only" is Weather and Shade). K5 is restated as what the engine does.
- 2026-11-14 Changed: the first scattering order takes the droplets' phase, Henyey-Greenstein plus Draine, as
  type data (M1.8, M5.1 and M5.3 written again; M5.8 is new). Part E of
  [first_principles_proof.py](../../../.orchestrate/evidence/CLOUDS/design-proof/first_principles_proof.py): the reference lobe
  is 3.9 times too bright at 5 degrees from the Sun and 2 to 3.4 times too dim looking away from it.
- 2026-11-14 Changed: drift is shown at the display's time and evolution stays on the tick (M1.1, M2.7, M3.4 and
  M7.4 written again; M2.11 is new). Part F: at 60x in a 40 m/s wind a near cloud would step 0 then 37 pixels.
- 2026-11-14 Changed: a game can place shapes itself, as directed shapes in the weather state, in a profile that
  places by the game and not by the hash (new items M1.12, M6.9 and M6.10), as an assumption.
- 2026-11-14 Changed: Broadsides may be copied where it does what the design states. The licence assumption was
  deleted, answered by the owner's words above; third-party material keeping its own licence is an assumption.
  The accepted library is the example's content from M6 (M6.6 written again from the old M10.2; the stand-ins
  are gone), M10.1's licence check is deleted, and M10 now judges the twelve shapes in the finished sky. M1.11
  was written again. The design names where Broadsides has each mechanism.
- 2026-11-14 Found while planning: the growth track's eleven key volumes are not in Broadsides' Git. They are in
  that folder's `tmp/evidence-store/cloud-route-2026-11-08/m2-authored-growth-v2/source-keys-replay.tar.gz`
  (SHA-256 `e24dcd2306836ac0843eed25341807403356d2bb3f1fb385c0f003ec37a63795`, verified), and
  `coherent_growth.py` there makes them again. M6's note says so.
- 2026-11-14 [The port decision](../../design/decisions/SEA-AND-CLOUD-PORT.md)'s cloud half now summarises this
  design in place of the 6 November profile. The module list's row, its licence line and its consolidation
  paragraph were brought into step. No seam ruling, contract, exact baseline or other module's item changed.
- 2026-11-14 Water was re-planned as one system: the sea's surface, optics and example now belong to `WATERS`, and
  `SEA` keeps only the wave field. M11 waits on `WATERS:M8` in place of `SEA:M8`, and its example is
  `examples/water` (package `water-scene`, `scripts/check_water_browser.mjs`). Nothing else of this module changed.
- 2026-11-14 Second design review: changes requested, two Must Fix
  ([review](../../../.orchestrate/evidence/CLOUDS/design-review.md)). A footprint cannot give a placed shape's shade under a
  slanting Sun, yet Shade without Sky was given footprints alone; and the Sun-disc spread on the first order's
  lobe removed 2% to 23% of its energy from 10 to 50 µm. The four earlier findings were found resolved.
- 2026-11-14 Resolved, a shape's shade: the Sun's path integrates the forms that are drawn, so Shade holds the
  leased volumes wherever Shapes is declared, with Sky or without. Headless still needs footprints only, and a
  cell in its column form is shaded through it in every profile. M6.2 and M8.9 written again; M1.15 and M6.12
  are new. M6.2's Sun-path bound is M6's own measured one, since a hard edge sits within a column's width.
  New assumption: a shadow-only scene with shapes keeps its library loaded.
- 2026-11-14 Found in [part H](../../../.orchestrate/evidence/CLOUDS/design-proof/second_revision_proof.py): the Sun's path
  must read a slab at its finest level. An average to the 80 m column spreads an opaque shape's shade, 0.11 to
  0.18 RMS against 0.01 to 0.05. Not chosen: a path from the column form in both profiles (0.04 to 0.14 RMS
  from the volume's shade), and a small always-resident coarse copy of each shape, which is that average.
- 2026-11-14 Resolved, the Sun's disc: the first order's phase is averaged over the disc in the model, by
  quadrature, and read from a table. Part G: it integrates to 1.000000 from 5 to 50 µm, and its mean cosine is
  the point Sun's times (1 + cos ρ)/2. Not chosen: the widened lobe scaled back to unit energy, a lobe of lower
  g that is up to 70% too bright 1° to 2° from the Sun. M1.8 keeps the point-Sun checks, M1.14 is new for the
  rendered phase, M5.1 is written again, and Broadsides' `spread` rule is not copied.
- 2026-11-14 Suggestion S1 taken: M5.1's local-reach check is scoped to a fixture with no detail erosion, where
  the full and the coarse density agree. It cost one clause and removed a check that could not pass as worded.
- 2026-11-14 Owner, through the lead: "Oh and for clouds we also need to be taking into account mist / fog. We
  want a plan that's able to deliver on top quality atmosphere." The lead's task: revise the plans so the
  atmosphere reaches shipped quality as a whole (sky, clouds, haze, mist and fog: ground fog, valley mist, fog
  banks over water, low cloud the camera can enter), lit consistently and changing with the weather and time of
  day, with one authority for each kind of state.
- 2026-11-14 Ownership settled from first principles, in
  [the module list](../ARCHITECTURE.md#the-atmosphere-as-a-whole). Fog is cloud at the ground, so the weather
  field owns every condensate and the amount of haze; `ATMOSPHERE` owns the air's optics and a view volume that
  integrates air, haze and this module's medium coefficients jointly near the camera; this module's trace
  carries condensate beyond a handover 300 to 500 m out. Not chosen: a separate fog provider below the cloud
  base, a second fog grid, an analytic height fog, and fog marched per pixel from the camera.
- 2026-11-14 Replaced, listed in [the design](DESIGN.md#judged-again-for-the-whole-atmosphere): fog as a later
  provider split from cloud by height; the camera and all geometry below the cloud base; a trace that ignores
  depth; haze under cloud as one number with no shafts; the Sun's path ending at the cloud base; and the reading
  that `ATMOSPHERE` is not reopened. The plan's assumption on the camera and geometry was rewritten.
- 2026-11-14 Added: cues K8 to K11; the surface field, the fog table, pooling, held and drifting rows, the
  ground cooling that makes mist follow the day, haze as a visual range, the point extinction and visual-range
  query, the Sun path's ground band with a surface visibility, medium coefficients, the handover, the interval a
  ray marches and its two stops, and the Ground capability. Milestones M13 (after M1), M14 to M16 (after M10)
  and items M11.8 to M11.10; M11 renamed. M8.2 now names a scene without the view volume. Rulings 6 to 8 are
  `ATMOSPHERE`'s own M7 and M8.
- 2026-11-14 M1's items are unchanged, and it builds what it was building. Its note gained one sentence: ground
  condensate is M13's. M3's note asks that the trace be written over the general interval.
- 2026-11-14 Reproduction: [whole_atmosphere_proof.py](../../../.orchestrate/evidence/CLOUDS/design-proof/whole_atmosphere_proof.py).
  The handover composes to the exact transmittance and to the in-scatter within 0.002; pooled mist covers 19%
  to 89% of a 200 m relief with no step; one integrated value forms mist by 22 h and clears it by 8 h, with none
  under overcast or wind; a ground band of 80 m columns and 9 heights is within 0.011 RMS in transmittance where
  a level-layer rule is off by up to 0.31; today's fixed haze is a 244 km visual range.
- 2026-11-14 Read for this: Hillaire 2015 (slide text), Unreal's volumetric fog documentation (whole), and the
  abstracts of Bauer 2019 and Kovalovs 2020. Not read: Bauer's deck (232 MB), Wronski 2014, the Nubis³ pages on
  low fog-like cloud beyond one quoted line. The plan's notes were shortened to hold it under its word limit.
- 2026-11-14 Found while resolving: within 2° of the Sun, part E of `first_principles_proof.py` used the widened
  lobe. Part G gives those figures again: the reference lobe is 60 times too dim at half a degree, not 46. The
  supplemental of Jendersie and d'Eon was read, sections 2 and 3.1. Plan notes were shortened to hold the plan
  under its word limit; no milestone's scope changed beyond the items named above.

- 2026-11-14 M1 builder implemented the renderer-free CPU weather authority, directed footprints and volume
  paths, density/conformance references, and point/disc optics. [Evidence](../../../.orchestrate/evidence/CLOUDS/M1.md) and
  [phase measurements](../../../.orchestrate/evidence/CLOUDS/M1-phase.md) distinguish the numerical proofs from later visuals.
  All 14 item checks and the full project gate passed before integration; the detailed counts and revisions
  are in the evidence. Provenance was inspected with no Broadsides file copied. Integration rebased onto
  `145cadb2` and correctly requested a replacement baseline proof after two covered upstream scripts changed.

- 2026-11-14 M1 integration refresh on `3cb38017` passed all 14 automated item checks. The exact verifier
  reported `PASS exact baselines` in 919.17 seconds: 38 and 4 native comparisons and 481 records in each
  Chrome set passed. The replacement covered-content key is
  `35ee716d5af06cc0e5cdcbaac1a9fe42ad061651dcdf20136fea84744a3a2fcc`; complete check outputs are retained
  under shared Git check key `fe466581b59a5ce1514b20dc`.

- 2026-11-14 M1 resumed after the clean-checkout verifier failed its 16 GiB disk preflight before
  `apple_tile_m2`, rather than an image comparison. The failed record on `bb86a1be` had passed all
  38 comparisons in `apple_tile_m1`. This session found only 15 GiB available and no running owned
  background job or open handle in this worktree's build output. Cleaning this worktree's reconstructible
  development build with `cargo clean --profile dev` removed 5.6 GiB (Cargo's reported logical size),
  restoring 20 GiB available. No references, bounds or capture preflights were changed. Verification
  below records the rerun; the earlier failure alone establishes no new baseline pass.

- 2026-11-14 The resumed item check passed all 14 automated commands. Exact baselines on `41362d03`
  passed in 914.51 seconds: 38 and 4 native comparisons, and 481 records in each of four Chrome sets.
  The covered-content key
  `35ee716d5af06cc0e5cdcbaac1a9fe42ad061651dcdf20136fea84744a3a2fcc` also matched `6ce3247b`.
  All 13 CPU/dependency commands passed there, under shared Git check key `3d502e1cc2edc60446e8eac2`.
  `./dev check-docs` passed after fixing two handoff links; the equivalent upstream fix is now kept.
  No retained baseline, sampling rule, numerical bound or M1 criterion changed.

- 2026-11-14 Rebased onto SEA M2 and dropped the duplicate private handoff-link fix. Covered inputs at
  `f83c2549` hash to `df6dcdc5e3fca468d0c8a0ae2ea9ad4cfff52c2c3fde8084b2aa2bd86e31293e`, matching
  [SEA's retained verifier record](../../../.orchestrate/evidence/SEA/M2-baselines.json): Mac and Chrome passed in
  965.46 seconds, with 38 and 4 native comparisons and 481 records in each of four Chrome sets.
  All 13 CPU/dependency commands were refreshed there, under shared Git check key `d82f679aa755f3194b973a13`.
  Canonical integration keeps GPU exclusivity and removes owned development builds before unlocking.

- 2026-11-14 `ATMOSPHERE`'s design review found this design's producer and its ruling 7 at odds: the ground
  band is filled with the whole path to the Sun, the cloud band's value included, while ruling 7 and M14.3
  had the consumer add the cloud band again, which squares an upper cloud's factor. Settled with `ATMOSPHERE`
  and the module list: the band holds the whole path and a receiver makes one read. Ruling 7's summary, the
  Sun's-path section's first paragraph and M14.3's second sentence now say so; the fill is unchanged. The
  handover's in-scatter figure is qualified by that review's bank at the ramp. No other item changed.

- 2026-11-14 [The design review of the ground revision](../../../.orchestrate/evidence/CLOUDS/design-review.md) asked for
  changes, four Must Fix. Re-planned; M1 is untouched. (1) The trace keeps a stop at every pixel's depth in
  place of two stops, and a carried stop is used only on its own surface; M15.1 and M15.7 rewritten. (2) A
  ground row's world factors (height over the surface, datum, shore) stay with the world and its air factors
  (extent, noise) ride the wind; the weather map holds only the latter; M13.3, M14.2 and M11.8 rewritten.
  (3) The headless point query is the coarse density, exact except through a placed shape known only by its
  footprint, where it is the column form and says so; M13.5 rewritten. Continued below.
- 2026-11-14 The same re-plan, continued. (4) One ceiling, `ATMOSPHERE`'s form, decides M13.6, M13.7, M14.2
  to M14.4 and M15.1 to M15.3, each with wrong substitutes that must fail; no item sets its own bound. Measuring
  it showed the far segment's single front distance 2.6 times outside the ceiling in 8 km haze, so the trace
  now takes the lent air in parts (a quarter of the ceiling); M3.6's form holds for a ray through one cloud.
  Suggestions taken: Chrome motion in M14.9, M15.9, M16.6 and M11.10, mist under MetalFX in M12.2, M11.1's
  owner, M11.2's water exclusion, and depth against density at amount zero. The figures are parts VII to XI of
  [the design proof](../../../.orchestrate/evidence/CLOUDS/design-proof/README.md).
- 2026-11-14 M1 was Blocked on two of its items: M1.2 made every answer of a clear column zero and M1.4 had
  top never step, so top jumped by the base's height at each clear/cloud transition
  ([review](../../../.orchestrate/evidence/CLOUDS/M1-review.md), [handoff](../../../.orchestrate/evidence/CLOUDS/M1-handoff.md)). Settled:
  type and base are the weather's in cloud and in clear air; a clear column has no thickness, its top exactly
  at its base, and its coverage, age and optical depth are exactly zero. The builder's proposal, top defined
  only in cloud with zero kept for clear air, was not taken: the weather map filters base and top, so a zero
  beside a cloud hangs cloud below the shared base; zero is a legal height for a deck on the ground; and M1.4
  would have had to stop naming top. Continued below.
- 2026-11-14 The same re-plan, continued. M1.2 and M1.4 are rewritten to agree. M1.4 names top and thickness,
  a type ramp between rows of different base, a point that turns from clear to cloudy, and a switched-on cell
  that must fail; it asks that halving the step shrink the largest change by a stated factor, not halve it.
  M1.12 says clear where it said zero. The design now says a placed shape's extents are its geometry and step
  at its silhouette, which M1.4 leaves out by name. The M1.6 fix on `build/clouds` (`08184d54`) stands. No
  other item, seam or bound changed; `ATMOSPHERE`, `WATERS` and the rest read none of these answers.
- 2026-11-14 M12 now waits for `APPLE-PRESENTATION:M7` and `M8`, the governor and MetalFX, which have done-when
  entries from today. M12.1 is unchanged. The design is unchanged.
- 2026-11-15 M13 review fixes on `2ea3a62be` give saturated radiative fog a finite cooling threshold
  and preserve footprint-only visibility's column sum without changing the older `Field` density calls.
  The full CPU crate suite passes. Three-day tests cover four moisture levels, and footprint integrals
  cover erosion 0/0.4/1, three scales, three rotations and partial envelopes. The unchanged reviewer probe
  now returns 1.5 at erosion 0.4 and exactly zero saturated amounts from 11:00 through afternoon.
  [Fresh proof and scope](../../../.orchestrate/evidence/CLOUDS/M13.md) retain the probe output; baseline and merge checks follow.
- 2026-11-16 M13's second-review fix on `0df0b5f26` confines footprint-sum preservation to visibility
  queries. Sun paths, physical density and both medium entry points retain column-form erosion.
  M13.1–9 CPU/dependency checks pass on mac-metal; new regressions cover eroded footprint-only and
  supplied-volume Sun rays at four elevations, partial envelopes, ground overlap and medium agreement.
  [The receipt](../../../.orchestrate/evidence/CLOUDS/M13-sun-path-fix.json) records source and output; existing visibility
  integral regressions still pass. No GPU speed, rendered fog or display qualification is claimed.
- 2026-11-16 Resumed M13 at `df12d883c`; all ten builder proofs remain recorded.
  The milestone helper confirms M13.1–9 on mac-metal. M13.10 returns the expected
  `NOT_ON_MAIN`, pending the shared exact-images run after merge. Its 600-second
  workspace gate times out during GPU tests without a reported test failure;
  canonical integration runs the gate with its merge timeout. [CPU evidence](../../../.orchestrate/evidence/CLOUDS/M13.md)
  includes the latest Sun-path and medium regressions; no visual claim is added.

- 2026-11-16 M2 resumes Weather/Shade with publication-owned weather, integer map axes and
  GPU-written atmosphere shade; CPU diagnostic and absent providers retain their paths.
  Mac Metal item probes, default-limit conformance, submitted display-time mapping and
  prescribed GPU-shade integration pass. [Bounds](../../../.orchestrate/evidence/CLOUDS/M2-conformance.md)
  retain the large coarse-grid/low-Sun errors and age's zero-contribution discontinuity.
  The workspace command passes; canonical integration proves its exact rebased source.
  [Cost](../../../.orchestrate/evidence/CLOUDS/M2-cost.json) records refresh and memory excess with investigations;
  [valley inspection](../../../.orchestrate/evidence/CLOUDS/M2.md) follows on the merged build.
- 2026-11-16 Planner: M2's block answered, on the lead's task ("settle and assign the shared display-time
  interface change before M2.7's uneven 60× shade motion can be completed"). The interpolation alpha stops at the
  committed tick, so it is not the display's time under a lead. `EFFECT-GRAPH` gains M4, the display phase, and
  M2 depends on it. Drift is taken at the phase, predicted past the tick from committed state. M2.7's inspection
  reads the time record and M2.11 covers both sides of a tick; M2's proof is reset.
  [The reading](../../../.orchestrate/evidence/EFFECT-GRAPH/M4-plan/README.md). M1's and M13's notes left the plan.
- 2026-11-16 Planner: M2's drift revised after the design review's one Must Fix (MF1), with `EFFECT-GRAPH`.
  One tick's travel carried across a prediction of several ticks stepped 6 m during a wind ramp with nothing
  changed. Travel past the committed tick is now carried a tick at a time by the step's own arithmetic, exact
  while the targets stand; a changed target corrects by the change. The phase describes the consumed target.
  M2.11 rewritten, M2.13 added for the model, M2.7 reads lead status.
  [Check](../../../.orchestrate/evidence/CLOUDS/M2-plan/display-travel.txt). S1 to S3 taken; S4 left, since M1 is Done.
- 2026-11-17 Planner, with `EFFECT-GRAPH` M4's re-plan: the design said display time is the consumed target less
  one tick, which is true only until the world's clock first stops. Three places now say it is the world's time
  ([the timing model](../EFFECT-GRAPH/DESIGN.md#the-timing-model)). No item and no mechanism changed: this module
  reads the tick and the phase as before.
  [Valley inspection](../../../.orchestrate/evidence/CLOUDS/M2.md) records the subsequent merged build.
- 2026-11-16 M2 source `5ec67bed0` merged with the workspace gate passing; fixed-still
  completion bookkeeping is corrected. M2.6's four views and receiver passage pass builder
  and fresh-agent inspection. M2.7's complete 60× sequence visibly steps unevenly.
  Submitted alpha alternates near .92 and 1, requiring 36.8/3.2 m wind steps at ~8 ms.
  [Proposal](../../../.orchestrate/evidence/CLOUDS/M2-temporal-blocker.md): the planner should assign a shared
  display-time policy to HOST/EFFECT-GRAPH that preserves unclipped target information;
  CLOUDS cannot recover it from the existing alpha. Other possible pop causes remain unisolated.

- 2026-11-17 M2 consumes EFFECT-GRAPH's display phase and predicts travel by the model's own
  tick arithmetic; ramps, target changes, cuts and repeated-tick GPU dispatch behavior pass.
  Source `05ca24a7d` merged with the workspace gate passing. The merged fixed views and
  selected 1×/60× motion pair pass builder inspection and a fresh visual opinion; a zero-wind
  control adds local formation/dissolution evidence. The loaded first pair and its steps remain
  retained. [Evidence](../../../.orchestrate/evidence/CLOUDS/M2-display-phase-captures/README.md) keeps complete
  sources, per-frame target/travel tables and sampled-image limits; no physical cadence claim.
- 2026-11-17 Ruling 8 now passes the haze's kind with its amount: the weather state holds an Ångström exponent
  beside the clear air's visual range, default 0, and the cloud selection hands both to `ATMOSPHERE`'s haze
  input ([ATMOSPHERE's check](../../../.orchestrate/evidence/ATMOSPHERE/haze-kind-check.md)). M16.4 gains the exponent's
  control and M16 gains M16.11. The visual range, the query and every built item are unchanged.

- 2026-11-17 M3 adds a development Sky trace/compose and far-aerial candidate at
  checkpoint `22181a666`, then retains a taller, more eroded third look. Three Metal
  diagnostic fixed stills and fresh opinions still fail M3.3's broad sunlit-side cue,
  reaching the plan's three-look stop. These are early, incomplete implementations:
  the phase, ambient integration and temporal pipeline remain provisional or absent.
  [Attempts](../../../.orchestrate/evidence/CLOUDS/M3-attempts/README.md) and
  [handoff](../../../.orchestrate/evidence/CLOUDS/M3-handoff.md) distinguish confirmed runs from open work.

- 2026-11-17 M3 resumes at `b911eb4a5` with uncommitted lighting and temporal work,
  retained in checkpoint `8f7f15c55`. Scoped Clippy, formatting, the Metal slab
  test and all three submitted-frame tests pass; M3.4 has builder proof.
  [Evidence](../../../.orchestrate/evidence/CLOUDS/M3-resume.md) distinguishes those tests from
  unproved lighting, far-air accuracy, motion quality and cost. The plan's recorded
  three-look stop still needs the lead's direction; no fourth look was taken.
  [The rewritten handoff](../../../.orchestrate/evidence/CLOUDS/M3-handoff.md) names the remaining work.

- 2026-11-17 The owner said “Carry on with M3”; source `b845ab8bb` adds retained
  far-air/slab/shadow-only probes and bounded air parts. `e706eef48` records
  M3.5, M3.6, M3.8, M3.10 and M3.11 builder proofs alongside M3.4.
  [Three resumed looks](../../../.orchestrate/evidence/CLOUDS/M3-resumed-looks/README.md) still fail
  bright sunlit sides; fine Sun grids and lower water do not recover them.
  An unshadowed diagnostic suggests cache refinement alone is insufficient;
  this is not a proven failure of the model. [Costs](../../../.orchestrate/evidence/CLOUDS/M3-cost.md)
  retain the over-refresh investigations; the lead is asked for a lighting diagnosis.

- 2026-11-17 M3's focused diagnosis at `843203a07` retains six Metal rays and
  an independent f64 source/transport reference, with [point and pixel tables](../../../.orchestrate/evidence/CLOUDS/M3-lighting-diagnosis/README.md).
  Density, phase, ambient and local-source arithmetic agree closely; the Sun
  cache retains up to 0.2882 absolute T error against its own split model.
  Noon RGB pixels differ by at most 1.1%; no production lighting fix or fresh
  visual look is claimed. A planner ruling on lighting/exposure and that cache
  approximation is requested; [handoff](../../../.orchestrate/evidence/CLOUDS/M3-handoff.md) records checks and limits.

- 2026-11-17 M3 resumes with a cumulative Sun-depth interpolant at `851a7a126`.
  [The independent reconstruction](../../../.orchestrate/evidence/CLOUDS/M3-sun-reconstruction/README.md)
  reproduces the old cache error; the selected height cubic reduces maximum T
  error from 0.2882 to 0.1802 without a light gain or added resources.
  Metal cumulative-depth and native route-admission tests pass; a bounded
  native capture route admits M3's ten-second pan. Visual and quality/cost
  acceptance remain separate from this numerical correction.

- 2026-11-17 Plan, answering M3's block (`needs_context`: a ruling on the multiple-scattering model). [Cloud light](DESIGN.md#cloud-light)'s
  Sun term is now a beam (the droplet's phase thinned at its broad lobe's rate, and one middle lobe) and a diffuse two-stream
  solution along the Sun column, with a lit plane from two depths and a view boundary, in place of four fixed orders whose weights sum to one.
  [Parts XII to XVI](../../../.orchestrate/evidence/CLOUDS/design-proof/multiple-scattering-proof.txt) hold it to photon transport: a level layer's returned flux within
  0.017 from a 45° Sun up; box faces typically a factor of 1.35 out, where the four orders are 40 and octaves 14. M3.6 and M5.1 are
  written again; M3.13, M3.14 and M14.13 are new; M2's note shrinks to its review. M1.8's and M13.7's clauses on the orders stand as
  built until M14.13 removes `Orders`: rewording them would send two Done milestones back through build and review for no change
  in what is built. The design needs a review before M3 resumes.

- 2026-11-17 Human: "Ok let's lower the bar." Thrum is a game engine: the most plausible result as fast as possible, not physical
  accuracy; references become diagnostics. Plan: [how the module is proved](DESIGN.md#how-the-module-is-proved) replaces both numerical
  acceptance sections. Dropped M3.13, M3.14, M5.1, M5.5, M15.2 and M15.3. Rewritten without reference bounds: M3.5, M3.6, M3.8, M4.1,
  M6.2, M6.9, M7.6, M12.4, M14.2 to M14.4, M14.13, M15.1 and M15.4. Eleven cost records pass on their check alone. The Sun term stays
  as a starting point a builder may tune by eye. Design review MF1 is answered by a boundary weight: the view boundary is off inside
  the handover for both integrators and fades in beyond it, so near and far fog take one source. No item of a Done milestone changed.

- 2026-11-18 Plan, on the lead's task to resolve [the design review](../../../.orchestrate/evidence/CLOUDS/design-review.md)'s MF1, which read the design
  before the boundary weight of the entry above. Settled as one boundary rule for every consumer of the Sun term, with both integrators
  taking the term and its depths through the same two shader functions; [part XVII](../../../.orchestrate/evidence/CLOUDS/design-proof/handover-light-proof.txt)
  and [the proof's README](../../../.orchestrate/evidence/CLOUDS/design-proof/README.md) hold the cases and figures. M14.13 is written again and M15.13,
  an inspection, is new. S5 taken in the design; M2.11's wording and S4's M1.2 are left, since M2 and M1 are Done. No item of a Done
  milestone changed. The design needs a review.

- 2026-11-18 Plan, on the lead's task to resolve [the design review](../../../.orchestrate/evidence/CLOUDS/design-review.md)'s two findings with the
  smallest check each. MF1: presence probes passed a GPU drawing twice the query's extinction, so M14.2 gains one sight line whose
  optical depth is held to the public query's, M6.9 the map's column at a point inside a directed shape, and M6.2 and M7.6 the drawn
  column's upper bound at a point inside, each at the allowance its test states and each failing at twice the amount. MF2: M3.9's
  check also runs `cloud_cost.py refuse`, which passes only when a record with no clouds-visible run is turned away; `check` holds the
  record and its fresh measurement to one list. No budget and no reviewer question is added. Taken: the M3 test handoff, as a note.
  Left: S5's M2.11 and S4's M1.2, since M2 and M1 are Done. No item of a Done milestone changed. The design needs a review.

- 2026-11-18 Plan, answering M3's block (`needs_context`: how to break up the repeated domes and shelves three shape trials left;
  work on `build/clouds` at `6c696409396a`, unmerged). Cause, from its code and [part XVIII](../../../.orchestrate/evidence/CLOUDS/design-proof/README.md):
  a cell's column was one dome, whose scaled outline is the same for every cell, under one octave of 200 m noise, so pitch, depth and
  taper only resized one outline; the shelf is a shallow cell's dome under a deep one's. Decided: the column is
  [a cluster of turrets](DESIGN.md#one-weather-field-in-the-air-frame) under the cell's dome, and [the shape noise](DESIGN.md#one-density-in-m¹)
  is a billow field in one tiling volume, as shipped clouds form theirs. A billow field on the dome alone left the dome. M3.1 is written
  again to name the cue. M2.2's test compares each map level with the model's column at that level's footprint; its statement stands.
  The level dark band is not explained: risk 12 says what to do first. No interface or Done item changed. The design needs a review.

- 2026-11-18 Plan, on the lead's task to resolve [the design review](../../../.orchestrate/evidence/CLOUDS/design-review.md)'s two findings on the turret
  revision. MF1: no share stands in for unresolved turrets. The turret field takes no footprint, and every level of
  [the weather map](DESIGN.md#the-weather-map) holds the query's column at its texel's centre, as M2 built it; the far level samples
  turrets, which M3.2 judges. This replaces the entry above's footprint comparison: M2.2's test compares at centres, as written. MF2:
  one clearing factor scales a cell's coverage with its thickness before cells combine. [Part XVIII](../../../.orchestrate/evidence/CLOUDS/design-proof/cloud-shape-proof.txt)
  is corrected and holds both cases; its turret figures moved to 0.090 and 0.243. M3.15 is new. The review listed no Suggestions; of
  MF1's two routes the point column was taken, since an area value needs a second rule and a new M2 test. No interface or Done item
  changed. The design needs a review.

- 2026-11-18 Plan, answering M3's second block (`needs_context`: three turret looks kept a bright toward-Sun underside under a dark
  stripe; work on `build/clouds` at `f38c7d77ad24`, unmerged). Of the lead's two routes, the cause was named and the cue stays in M3:
  controls on Metal put it in the lit plane inferred at each sample. Decided: [the type sets the plane](DESIGN.md#cloud-light), level
  for a layered type and halfway to the Sun for a heaped one, with no depth read for it.
  [The record](../../../.orchestrate/evidence/CLOUDS/M3-plane/README.md#the-decision) holds the figures, the routes not taken and what it costs.
  Risk 12 is written again, and M3.3's question gains the plane. No interface or Done item changed. The design needs a review.

- 2026-11-18 Plan, answering M3's third block (`needs_context`; work on `build/clouds` at `5f84d354a3bf`, unmerged). Lead decision:
  "Move M3.1's form cue (domes, shelves, the silhouette break) out of M3 into a later CLOUDS milestone that comes after the other
  cloud work", after about 12 h of look tuning and one Metal trial of erosion 0.20 that did not clear it. M3.1 is written again to
  ask for the sky at a glance, which the retained captures show. M17 is new, between M11 and M12, with the form cue as M17.1, a
  Chrome look, a regression look and the query tests. [Risk 2](DESIGN.md#risks) carries the erosion diagnosis, what was tried and
  what is unexplained; until M17 the named flaws fail no other item. No mechanism, interface or Done item changed, and no new look
  is planned in M3. The design needs a review.

- 2026-11-18 Plan, resolving the two findings of the design review of the parking. M17.1 and M17.2 judge the fair preset with the
  placed share at 0, a sky of weather alone, from 2 m and from 40 m on both targets, and the form flaws are excused only until M17
  starts. M17.3 looks at the presets as they ship. The earlier attribution suggestion on the lit plane is taken. M3 and M4 are
  unchanged, and no mechanism or interface changed. [The record](../../../.orchestrate/evidence/CLOUDS/M17-plan.md) holds each finding and its
  answer. The design needs a review.
- 2026-11-17 The corrected-source fresh look still fails M3.3's bright side.
  [Independent photon transport](../../../.orchestrate/evidence/CLOUDS/M3-model-diagnosis/README.md)
  reflects 84.456% at thick-slab V1 noon versus the planned formula's 5.489%.
  Proposed for the planner: retain the droplet first order and Beer transport,
  replacing higher orders with a conservative, physically validated source.
  [Motion diagnostics](../../../.orchestrate/evidence/CLOUDS/M3-motion-diagnostics/README.md)
  find stride-one edges cleaner; final integrated visual/cost proofs stay open.

- 2026-11-18 M3 implements the beam and diffuse light and anchors far-air transmission at 32 km.
  [Three independent Metal looks](../../../.orchestrate/evidence/CLOUDS/M3-beam/README.md) show bright lit faces
  and clean ridge occlusion, but repeat shallow domes and shelves. M3.1 hits the three-look stop.
  M3.2's far range and M3.7's stable motion and cut sharpness remain open.
  Required-GPU transport, frame contract, shadow-only and far-air checks pass.
  The [paired cost and refusal check](../../../.orchestrate/evidence/CLOUDS/M3-cost.md) pass under load.

- 2026-11-18 M3 resumes on the owner's instruction. [Metal horizon and motion proofs](../../../.orchestrate/evidence/CLOUDS/M3-refresh/README.md)
  retain the corrected far-plane composition and complete half-extent refresh.
  M3.2 and M3.7 have builder evidence. The frame contract and loaded cost/refusal checks pass.
  Three more shape trials retain the deeper mature cells and still expose repeated domes and shelves.
  M3.1 remains open under the plan's three-look stop.

- 2026-11-18 M3 builds cleared turrets and shared GPU billow noise at `acbf93577`.
  [Metal evidence](../../../.orchestrate/evidence/CLOUDS/M3-turrets/README.md) covers clearing and exact weather centres,
  the distant haze, and first-frame cost. Three turret looks still show shelves and a bright underside
  in the toward-Sun views. Isolating beam, diffuse and ambient places the strongest stripe in solar diffuse.
  M3.1 and M3.3 remain open. The [handoff](../../../.orchestrate/evidence/CLOUDS/M3-handoff.md) records the stop and next diagnosis.

- 2026-11-18 M3 sets the diffuse plane from the resolved type at `8fd3e8108`, removing three column reads per lit sample.
  [Metal proof](../../../.orchestrate/evidence/CLOUDS/M3-type-plane/README.md) passes the lighting and ridge checks, and refreshes the horizon and motion evidence.
  The [first visible submission](../../../.orchestrate/evidence/CLOUDS/M3-cost.md) cost 42.770 ms under load. The cost check and its refusal passed.
  M3.1 still shows shelves and an overhead fold at turns 0.25, 0.50 and 0.75. The fold survives in the trace's opacity.
  The plan limits tuning to the turn. The [handoff](../../../.orchestrate/evidence/CLOUDS/M3-handoff.md) records the remaining form problem.

- 2026-11-18 The lead's one [Metal look at erosion 0.20](../../../.orchestrate/evidence/CLOUDS/M3-erosion/README.md#metal-trial-at-020) completed all seven fixed views.
  The builder and independent inspector still saw shelves, an overhead silhouette break and repeated caps.
  M3.1 remains open. The branch restores 0.61 for the prior passing proofs.
  The lead's next step is to move the form cue to a later milestone.

- 2026-11-19 M3.1 passes the revised whole-sky inspection on the retained 0.61 Metal matrix.
  [The six views and lossless translation pair](../../../.orchestrate/evidence/CLOUDS/M3-type-plane/README.md#m31-form)
  show separate clouds with open gaps and relative motion between near crests and distant clusters.
  Integrating with RENDER-2D updates four V1 graph snapshot entries for M3's imported noise textures.
  Shade adds the shared shape texture, and Sky also adds detail. Pass order, transient lifetimes and the other 18 entries match.

- 2026-11-19 M3.9 checks all 31 named byte counts in both committed and fresh Sky runs.
  [The Metal cost check](../../../.orchestrate/evidence/CLOUDS/M3-cost.md#m39-review-fix) passed and the refusal controls rejected
  the all-absent record and all 31 single-resource omissions.

- 2026-11-19 M4 carries Shade and Sky into the Chrome game, including cooked-valley attachment.
  The [target evidence](../../../.orchestrate/evidence/CLOUDS/M4/README.md) records both Chrome checks, the matched portable Metal
  stills, the valley shade passing the receivers, and the ten-second pan at the page's callback cadence.
  The shared Metal and Chrome test expresses thickness and optical-depth errors in the M2 fixture's physical scale.
  The shared `exact-images` check supplies the merged baseline verdict.

- 2026-11-19 M4 releases the lifecycle observer's device handles and unloads the recovered page before closing
  Chrome. The [shutdown evidence](../../../.orchestrate/evidence/CLOUDS/M4/README.md#chrome-shutdown-after-device-recovery)
  records the verifier's shutdown timeout and the follow-up Chrome runs.

- 2026-11-20 M4.2 now checks each written Sun-path ground slice against an independent replay through the verified
  weather map and carries that comparison through retained rows. The [Chrome lifecycle evidence](../../../.orchestrate/evidence/CLOUDS/M4/README.md#m42-ground-field-review-correction)
  records 19 passing submissions, including five on the replacement device. The review's constant-depth control
  fails at the first ground-slice texel. The production Sun-path shader assembles to the same bytes.

- 2026-11-20 M5 tunes the heaped diffuse plane, densifies Sun-path height nodes and extends the local march at grazing angles.
  [Metal and Chrome evidence](../../../.orchestrate/evidence/CLOUDS/M5/README.md) shows the same noon relief and cloud shade,
  the last pink light on the tall cloud, star occlusion, and the held 30° aureole through two 20-second pans.
  Fine shading terraces remain in some native crops. The dusk evidence records gaps between submitted frames.
  The [paired 1440p fixture](../../../tests/fixtures/clouds/low-sun-cost.json) records the loaded timing tripwires and the 32 MiB increase.
  The shared exact-image check supplies the verdict on the merged work.
- 2026-11-20 Planner, from the cleanup review (L8-05, L8-07): M14.13's check searched two crate folders with `! grep`, which passes if either is renamed; it now searches all of `crates` and `examples`. M6.6, M12.4 and M12.9 named files under `docs/evidence`, which the merge refuses; they now name this milestone's evidence and the provenance record in the module's evidence folder. Where provenance records are kept in Git is an open assumption in [DEAD-TOOLS' plan](../DEAD-TOOLS/PLAN.md). All four milestones were Not Started.
- 2026-11-20 Planner, on the owner's decision of that day as the lead gave it: provenance records are tracked in Git. M6.6 and M12.9 now name the module's provenance record tracked under `docs/provenance`, and M6 waits for `DEAD-TOOLS` M5, which puts it there, so the first copied library is recorded where a clone gets it. The design still names the working-folder file; `ORCHESTRATE.md` says that means the tracked record, and the design is corrected at this module's next re-plan.

- 2026-11-20 M5 filters the cached Sun depths at grazing elevations and resolves the closest backlit rims with a bounded direct march.
  Metal and Chrome inspection found warm flanks, cast shade, bright rims around darker cores, and steady held 30° pans.
  The 4° valley view retains foreground aerial warmth. The closer views separate the dark cores from the rims.
  The native route prepares at the authored angle. The 45° pitch and 270° yaw routes reached their first Metal submission.
  [Target captures and diagnostics](../../../.orchestrate/evidence/CLOUDS/M5/continued/README.md) record the corrections.
  The [loaded 1440p pair](../../../tests/fixtures/clouds/low-sun-cost.json) records first fill, trace and compose tripwires.

- 2026-11-23 M3 planning archive. The handoff at `5f84d354a3bf` can be read with
  `git show 5f84d354a3bf:docs/evidence/CLOUDS/M3-handoff.md`. The retained type-plane captures used
  erosion 0.61 for the at-a-glance inspection. M17 carries the close-up form work.

## M18 workspace timing baseline

- 2026-11-23 Both cases stopped at ten seconds in the workspace run at `747909d1c` and passed its isolated retry. Both also exhausted the retry in the failed attempt at that same commit. Times below are from the passing retry.

| Seconds | Test |
|---:|---|
| 5.437 | `thrum-clouds::it portable_limits_gpu::weather_and_sun_path_work_with_default_limits` |
| 5.215 | `thrum-clouds::it sun_path_gpu::coarse_sun_paths_match_the_cpu_reference` |

- 2026-11-23 Design review Must Fix 1: M18.1 now selects both GPU cases in the workspace Nextest build with
  its normal parallel scheduling. The first focused run must show both passing within 9 seconds each under
  builder load, leaving 1 second before the 10-second limit. Isolated times are recorded for comparison.
- 2026-11-23 Design review suggestions: corrected the provenance and historical Git paths so builders can find
  both records, and scoped the Chrome runner instruction to the V1 game so M11.5 uses the water scene's runner.

- 2026-11-23 M18.1 uses a 96-square weather map and 16-square Sun-path grids. The original assertions and
  tolerances pass on both Metal profiles. With the default workspace scheduling the first focused run took
  2.139 s native and 2.145 s portable. The isolated runs took 2.309 s and 2.083 s respectively.
  [Mac Metal evidence](../../../.orchestrate/evidence/CLOUDS/M18/README.md).

## M6 review fixes

- 2026-11-23 The headless query applies authored slab floors and marks footprint estimates from hash-selected cells.
  The game scripts only its own demo shapes. Placement storage retains metadata and rows, with Metal evidence of
  80 bytes for a drifting instance, 144 after changing the weather anchor and zero on an unchanged frame.
- The mixed demo spreads formation across weather time, including the distant bank at the placed range. The
  visible slab uses bounded filtering at billow scale. Builder and fresh inspection found matching edge softness,
  no placement seam and both overlap directions in the Metal matrix. Consecutive 1× and 60× submissions show a
  continuous range crossing. Chrome submitted the resident R8 stacks with no validation errors.
  [Target evidence and reproduction](../../../.orchestrate/evidence/CLOUDS/M6/recheck/README.md).

- 2026-11-24 M6.3 retains the placed-weather map until its windows or instance data change. On Metal, the
  paused capture and in-place pan queued zero placement bytes, skipped the map pass and kept identical
  texels. Drift queued one 80-byte row. Moving the fixture's anchor queued 176 bytes, including both changed
  relative windows. Restoring residency while paused updated the volume weight and preserved column optical
  depth. [Metal test and reproduction](../../../.orchestrate/evidence/CLOUDS/M6/map-refresh/README.md).

- 2026-11-24 M6.2 refreshes the placed cloud's Sun path when a paused camera changes its form or
  moves a Sun window. Metal readbacks match a fresh host at the same weather tick and 20° Sun for
  both moves. Repeated destination frames upload zero placement bytes and skip the placed map.
  [Paused camera proof](../../../.orchestrate/evidence/CLOUDS/M6/paused-camera/README.md).

## WP7 builder checkpoint

- 2026-11-24 The V1 valley now has four weather presets, a four-minute weather sequence, and held-Sun captures for wind and cloud life on both targets. Metal tests establish exact zero-coverage identity and CPU/GPU agreement on the weather map and traced columns. The paired capture-off 1440p record measures fair, broken and overcast under the same view. [Builder evidence](../../../.orchestrate/evidence/CLOUDS/WP7/README.md).
- The fixed captures still lack distinct broken-bank gap edges and enough overcast underside relief at a 15° Sun. In consecutive Metal submissions, the return to clear drops part of the overhead bank visibly. The wind receipts establish equal travel across consecutive scheduled targets. The realtime takes leave the visible cadence and the three complete lives in broken weather open. [Handoff](../../../.orchestrate/evidence/CLOUDS/WP7-handoff.md).
- 2026-11-24 A deeper condensation ramp gives overcast a shaped underside at 15° while hiding the disc. At intermediate coverage the deck openings also evolve on the pitch-scale field. The existing Sun-path comparisons still pass. Independent inspection follows three whole fair and broken cloud lives on Metal at each speed. The fair 60× retake resolves the earlier hitch across ten consecutive ticks. [Lifetime evidence](../../../.orchestrate/evidence/CLOUDS/WP7/life-qualification.md).
- The matched Metal matrix covers both Sun angles at both heights. Sunward noon views on Metal and Chrome show bright broken-bank gap edges and distinguish the diffuse overcast glow from the clear solar disc. Chrome retained 2,721 exact 60× images and independent inspection followed three whole lives. [Preset and Chrome evidence](../../../.orchestrate/evidence/CLOUDS/WP7/weather-looks-qualification.md).
- Faster weather-row refresh during global ramps removes the clearing spur's abrupt retreat. The longer opening stage leaves time for the holes to grow. The layered type stays in effect until coverage reaches zero, so no late cumulus grows. Independent inspection passed the full four-minute Metal sequence. [Realtime evidence](../../../.orchestrate/evidence/CLOUDS/WP7/last-clear-opinion.md).
- The explicit 1× Metal wind turn preserves the crown and its linked shade. The 60× retake retains 2,425
  exact frames and contains visible longer steps where render work overruns scheduled opportunities. The
  Sun-path shader avoids optical reads for empty columns and both measured pairs show shorter passes.
  Those larger steps were visible in neighboring originals. [Retake evidence and diagnosis](../../../.orchestrate/evidence/CLOUDS/WP7/wind-final.md).
- The offscreen capture clock now keeps a future display target when its request runs late. Metal traces
  distinguish missed requests from occupied frame slots and preserve both in the record. The rebased cloud
  column fixture explicitly selects the existing path without the view volume.
  [Target and thread timing](../../../.orchestrate/evidence/CLOUDS/WP7/wind-host-stage-join.json).
- The same 120 Hz Metal release route retained 2,640 exact images without skipped targets or frame-slot
  refusals. The four longest submission intervals still sampled adjacent future targets, and neighboring
  originals show even cloud and shade travel. The loaded comparisons preserve the remaining misses.
  [Wind qualification](../../../.orchestrate/evidence/CLOUDS/WP7/wind-qualified.md).

## WP7 review repair checkpoint

- 2026-11-25 The first review repair passed the Metal and Chrome stills by lifting the bounds of nearby weather columns. The full cloud-model suite caught the mismatch with the shared condensation-level contract. The next candidate preserves that level and shapes the visible bank with erosion inside its column. The 45 cloud-model tests pass after restoring the contract. [Contract failure](../../../.orchestrate/evidence/CLOUDS/WP7/fix/lift-cloud-model-tests.log) · [Retest](../../../.orchestrate/evidence/CLOUDS/WP7/fix/within-cloud-model-tests.log)
- The paired cost check generates its investigation from the passes and work measured in its own run. The earlier fixture retains its own attributed notes. [Stale report rejection](../../../.orchestrate/evidence/CLOUDS/WP7/fix/cost-provenance-regression.txt)
- The deeper intermediate type retains the common condensation level. It gives broken banks visible lobes and illuminated irregular gaps through the skyline. The current compiled build passed the three executable WP7 items and independent fixed inspection at both heights and Sun angles on Metal. Chrome's noon stills also passed. [Metal matrix](../../../.orchestrate/evidence/CLOUDS/WP7/fix/WP7.1-metal-appearance.md) · [Cross-target opinion](../../../.orchestrate/evidence/CLOUDS/WP7/fix/deep-bank-opinion.md) · [Executable items](../../../.orchestrate/evidence/CLOUDS/WP7/fix/deep-item-checks.json)
- The bank texture keeps its own world phase across 200 m render-anchor changes. The fresh Metal cycle preserves overhead landmarks through all four weather transitions, including the three points where the previous build jumped. Metal and Chrome motion inspections followed distinct lives at the required rates. The 720p Apple Tile fast-wind take and the two straight 1× controls each retain 2,514 consecutive 120 Hz intervals, and the 480p turn and still-air controls also retain consecutive samples. [Metal cycle](../../../.orchestrate/evidence/CLOUDS/WP7/fix/phase-cycle-opinion.md) · [Metal lifetimes](../../../.orchestrate/evidence/CLOUDS/WP7/fix/WP7.5-metal-lifetimes.md) · [Chrome](../../../.orchestrate/evidence/CLOUDS/WP7/fix/WP7.7-chrome.md) · [Wind](../../../.orchestrate/evidence/CLOUDS/WP7/fix/WP7.4-metal-wind.md)

## WP7 second review repair

- 2026-11-25 Broken banks use the same broad shape in the visible layer, the retained Sun path, the browser ground-reference shader, and the CPU full and coarse density. At the matched Metal gap the visible and ground optical depths are 0.0039 and 0.0028. At the adjacent occupied bank they are 1.528 and 1.647. Both paths agree with their CPU references within the test tolerance. The weather-map check covers the shipped broken endpoint and its ramps. [Metal and CPU evidence](../../../.orchestrate/evidence/CLOUDS/WP7/r3/WP7.6-metal.md)
- The repaired broken sky retains relief and bright edges in the fixed Metal and Chrome views. The four-minute Metal sequence preserves the overhead landmarks as the holes close and reopen. Orchestrate passed its executable checks and the branch test command. [Fixed views](../../../.orchestrate/evidence/CLOUDS/WP7/r3/fixed-weather.md) · [Weather cycle](../../../.orchestrate/evidence/CLOUDS/WP7/r3/WP7.3-metal-cycle.md) · [Executable checks](../../../.orchestrate/evidence/CLOUDS/WP7/r3/item-checks.log)
- The normal-window wind cadence still needs a capture-off run on the built-in 120 Hz panel. At 1920×1080 offscreen, tracing fewer texels reduced refused views in one trial. Host skips and capture omissions persisted in other trials, including the clouds-absent control. [Timing and conditions](../../../.orchestrate/evidence/CLOUDS/WP7/r3/1080-diagnosis.json)

## WP7 normal-window cadence retake

- 2026-11-25 On the built-in 120 Hz panel at 1920×1080 with pixel capture off, the rebased Metal release submitted 276 of 492 refresh targets at 40 m/s and 60×. The longest interval was 91.667 ms. The clouds-absent control submitted 490 of 492 under a different host load. The earlier build also missed targets in the four live steady-wind settings. [Window cadence and controls](../../../.orchestrate/evidence/CLOUDS/WP7/WP7.4-panel-retake.md)
- The bounded window's GPU timestamp queries materially affected cadence even with the pixel tap off. At 40 m/s and 60×, a same-binary comparison submitted 334 of 492 targets with timestamps and 492 without. The longer timestamp-free takes hit all 2,412 targets in still air and at 10 m/s. Other wind cases still missed targets. The opt-in wind observation records the ordinary 1920×1080 window without forced timing queries or scripted camera edits. [Timing comparison and sustained takes](../../../.orchestrate/evidence/CLOUDS/WP7/r7/timestamp-cadence.md)
- The passive observer recorded at least one uninterrupted 20-second interval for each wind condition in the 1920×1080 Metal window on the built-in 120 Hz panel. At 40 m/s and 1×, two separate takes reached every target. The matching 1080p originals show the cloud relief and shade moving together and staying in place across the 90° wind change. Earlier missed refreshes and the first turn take's readback losses are retained alongside the qualification. [Window and visual proof](../../../.orchestrate/evidence/CLOUDS/WP7/r8/WP7.4-metal-window-and-wind.md)

## WP7 ordinary window timing policy

- 2026-11-25 The normal bounded window prints its report with GPU timestamps disabled while the frame profiler is closed. Explicit report and pan qualification still request timestamps. Wind qualification inherits the window policy. The shared-GPU retake recorded untimed samples and missed refreshes. The subsequent panel run was fully occluded at the lock screen. [Window evidence](../../../.orchestrate/evidence/CLOUDS/WP7/r9/README.md)
- The fresh 1080p Metal T2 wind take retained 2,519 verified submitted images over 22 seconds at 40 m/s and 60×. Successive images around 14 seconds show the cloud relief and shade moving together. [Submitted-image evidence](../../../.orchestrate/evidence/CLOUDS/WP7/r9/visual-fast/verified.json)

## WP7 ordinary release display proof

- 2026-11-25 The normal V1 window runs until closed and leaves GPU timestamps off with the
  profiler closed. Its exit report counts successive surface submissions for future
  display targets. The built-in 120 Hz panel held all five wind conditions for at least
  20 consecutive seconds, including 29.57 seconds across the 90° turn and 41.37 seconds
  at 40 m/s and 60×. Capture and observers were off. Loaded trials also missed
  refreshes. [Release build and display receipts](../../../.orchestrate/evidence/CLOUDS/WP7/r11/README.md)

## WP7 diagnosis

- 2026-11-25 Planner, after four failed reviews, three on WP7.4. The plan was at fault. WP7.4 held two claims
  as one. Every review passed the clouds' own motion; the one no was whether the whole frame reaches the display
  at every refresh, and for that the item gave no protocol, no pass rule and no instrument. Each review measured
  a different run and each repair answered the last one. On one binary the builder's eighteen display receipts
  served 46% to 99.7% of their refreshes; in both ordered series the early runs held and the late ones did not,
  whatever the wind; the exclusive GPU lock did not change that; and the window's report counted targets sampled
  before encoding, which overstated one run and reported 0.125 s for a still-air run that presented 5,400 frames
  in 5,414 callbacks. [The evidence read](../../../.orchestrate/evidence/CLOUDS/WP7-diagnosis.md)
- WP7.4 before: "... clouds drift in world space at the wind's speed with their shade under them, by even steps
  from frame to frame at the display's refresh, and no texture slides inside a cloud's shape. A change of wind
  direction turns the drift and does not move a cloud." Now: the same drift, shade and turn, with the steps
  judged by each frame's display target (equal over one refresh, in proportion across a skipped one), as a
  numbered list. Held refresh moved, unweakened, to WP20.
- WP19 and WP20 are new, after WP7. WP19: the window's account of every refresh opportunity, placed by the time
  of the present call, with where each loss happened; a wind series with a clouds-absent run on each side of
  every cloud run, taken before any repair; the clouds' causes fixed and the window's proposed to
  `PLATFORM-RUNTIME-MAC`. WP20, `"alone": true`: the series once with no other agent working, each cloud run
  holding the refresh as the clouds-absent runs beside it do, in the release game with no frame limit or cap.
  WP12.10 is new: the series' two commands leave the cost tool when the module closes.
- Review 4's second finding, the governor qualification losing GPU timestamps, needs no item here:
  `APPLE-PRESENTATION` fixed it at `d7d9d5ddf` by asking for timing in its own proof.
- The design gains [Holding the display's refresh while clouds drift](DESIGN.md#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20);
  "no timing figure decides an item" keeps one exception, WP20, on the lead's words in this task: "Keep the
  bar: the player's ordinary game holds the display's refresh with clouds drifting; don't weaken it to a bounded
  or capped run."
- PLAN.md: WP18's and WP6's notes shrank to their review links, both being Done. WP18's assumption, "1 second
  below the existing 10-second timeout is enough headroom" for its focused parallel run, left the open list with
  the work package Done on it.

## Design review of 25 November

- 2026-11-25 Planner, after [the design review at `cbd6873e4`](../../../.orchestrate/evidence/CLOUDS/design-review.md):
  five Must Fix findings, all on the proof of held refresh. No mechanism of the sky and no interface changed.
- Must Fix 1, WP20 could pass while the player saw a repeated frame. A lost refresh is now counted from the
  OS-reported presented times, by `PLATFORM-RUNTIME-MAC`'s witness, on every run of the wind series, the turn
  included. The window's account only says where the game let a refresh go, with a sixth place, after the
  present call. WP20.1, WP19.2 and WP19.3 are written again on that and are attended setup. The design no
  longer says WP12 holds the broken and overcast skies to the refresh: WP7.8, WP12.5 and WP12.6 record and
  investigate, and the plan carries that as an assumption. No WP12 item changed.
- Must Fix 2, WP19 could send a cloud regression to the window owner. Attribution now asks the whole frame
  what the cloud run loses that its clouds-absent neighbours do not: more than the neighbours is the clouds',
  whatever the cloud passes take by themselves, and only a loss the neighbours share is the game's own. A
  diagnostic run may end as not reproduced or not distinguished, and that ends nothing `BLOCKED`. A proposal
  in `PLATFORM-RUNTIME-MAC`'s log no longer stops WP19.
- Must Fix 3, WP7.4 could reject correct drift on a late frame. Its steps are judged by the display time
  between two frames, from each frame's tick and display phase. Equal steps are expected only of frames one
  refresh apart in display time. Across the turn the list asks for continuity while the cloud keeps travelling.
- Must Fix 4, WP20 made a count in a clouds-absent run an admission gate. That count fails nothing now. The
  record gives each cloud run's result beside what its neighbours lost, the losses go to
  `PLATFORM-RUNTIME-MAC`'s log, and only a cloud run that loses more than one refresh beyond the worse of its
  neighbours rejects the sky. The plan no longer ends `BLOCKED` on three series with poor controls; a series
  is "not a measurement" only for a missing or occluded run or presented times that do not cover the interval.
- Must Fix 5, WP19.1 kept every opportunity of a run in memory. The account keeps counts for the whole run and
  rows only inside a measured interval a launch asks for, and its test gains a sixth case for that bound.
- Suggestions, all three taken: the builder handoff and risk 13 point at the scheduled `exact-images` check;
  the two `git show` examples name `M3-handoff.md` again, as Git stored it; WP19.1's test runs as unit tests
  of `thrum-app`, a new test target being against the one-binary rule.
- WP19 and WP20 are renamed to what they now claim, and PLAN.md has WP19 build the `hold` command so the
  sitting only runs it.

## Second design review of 25 November

- 2026-11-25 Planner, after [the design review at `93fbf8f49`](../../../.orchestrate/evidence/CLOUDS/design-review.md):
  one Must Fix, on the proof of held refresh. No mechanism of the sky and no interface changed. This was the
  second review in a row to ask for changes, so no reviewer reads this revision before building.
- Must Fix 1, equal loss totals could pass a freeze at the wind turn and give it to the window. A cloud run
  now holds by its count and by its longest stall of consecutive lost refreshes, and a stall that stands out
  is never the game's own. WP20.1, WP19.2 and WP19.3 are written again
  ([detail](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-25-stalls.md)).
- New item WP19.4: the `hold` command gives the known answer on five scripted cases, the reviewer's among
  them, so the rule is proved before WP20's one attended sitting. It is deleted with the command in WP12.10.
- Suggestion taken: the design says the witness needs its joined submission and request
  records across both markers (841 joined drawables qualify, the 488 inside the markers fail coverage), apart
  from the account's rows, which stay bounded by the measured interval.
- Assumption extended (WP20's line in PLAN.md): the stall limit, and only a run's longest stall is compared,
  not how many it has. WP19.4 and the witness's records are in the design, not in WP19's note.

## WP7 cloud motion at display time

- 2026-11-25 Five realtime Metal takes verify WP7.4 under the revised inspection. The cloud and its shade
  hold in still air, travel together in wind, and bend without a jump through the 90° turn. At 60× the outline
  travels about twice as far across a double display interval as across adjacent single intervals. The
  three WP7 item commands passed on Metal. The previously inspected appearance, transitions and lifetimes
  retain their Metal and Chrome evidence. [Builder evidence](../../../.orchestrate/evidence/CLOUDS/WP7/display-time/README.md)

## WP19 refresh accounting checkpoint

- The Mac window accounts for present calls against display-link refresh intervals. Its ordinary exit report
  has whole-run counts, and an opt-in measurement retains rows. Nine refresh-account tests and the five
  scripted hold cases pass. [CPU evidence](../../../.orchestrate/evidence/CLOUDS/WP19/refresh-account-tests.log)
- The scoped Instruments recorder and the platform witness covered 20 seconds in each of the first five
  1920×1080 wind-series runs on the built-in panel. The display slept before the sixth run and set the
  console-lock flag. The first two paired cloud runs showed excess loss under shared load. The required
  diagnostics and the later series remain open at this checkpoint.
  [Partial series](../../../.orchestrate/evidence/CLOUDS/WP19/pre-repair-scoped/series.json) ·
  [Resume record](../../../.orchestrate/evidence/CLOUDS/WP19-handoff.md)

## WP19 paired cadence record

- Two complete eleven-run series on the built-in 120 Hz panel account for every lost refresh. The queue
  fix assigns pending present calls as soon as their interval becomes known. All ten refresh-account tests
  pass, including the regression from the rejected first attempt at the later series.
- The corrected accounting covers six entries from the first series. The five-refresh stall in the 10 m/s run
  did not recur. Four first-series excess places recurred and their cause remains unresolved. One entry went
  to the platform proposal. The cloud workload is unchanged.
  [Device evidence](../../../.orchestrate/evidence/CLOUDS/WP19/review-fixed-accounting/README.md)

- The merged cadence check rejected a clouds-absent run after one occluded Metal surface acquisition.
  AppKit reported zero window occlusion events and the panel stayed awake and unlocked. The default cadence
  command now keeps each rejected attempt and starts a whole new series after occlusion or an Instruments
  recording timeout, up to three attempts in total. The CPU tests cover fresh restarts, the retry limit
  and propagation of other failures.
  [Retained arm replay](../../../.orchestrate/evidence/CLOUDS/WP19/occlusion-replay.log)

- The review replay joins each lost refresh to the next shown drawable and its present call. The original
  loss counts and stall times are unchanged. A missing OS observation that can affect the measured interval
  withholds the cadence judgement. A later loss at a place establishes recurrence even when the paired count
  is within the neighbours' range. The recorder verifies a writable descriptor's path and file identity
  before it models or removes the scratch. [Review replay](../../../.orchestrate/evidence/CLOUDS/WP19/review-fixed-accounting/reviewer-replay.json)
- A refresh was lost just before a call that still served the display link's interval. The measured
  rows now export the drawable's own request outcome so the analyser can place that loss before the call.
  The ten refresh-account tests pass on the rebased build.
  [CPU proof](../../../.orchestrate/evidence/CLOUDS/WP19/review-refresh-account-tests.log)
- The rebased cadence check recorded all eleven arms and ran two timing diagnostics. Every recording has
  a verified scratch identity and cleanup receipt.
  [Device audit](../../../.orchestrate/evidence/CLOUDS/WP19/cadence-20261125T182649.431879Z/audit.json)

- An attended rerun reached an awake built-in panel, but the first game process exited with zero presents.
  Replays of the same build under the GPU lock measured AppKit occlusion and thousands of refused drawable
  acquisitions. A window-order sample showed another application above the cadence window during a run.
  The cadence launch now focuses its normal window once after preparation and writes the window conditions
  even when the game exits without a frame. The collector uses observed occlusion to reject and restart the
  whole default series, and it cycles the display during setup if a wake alone leaves the idle flag set.
  [Window order](../../../.orchestrate/evidence/CLOUDS/WP19/merged-retry-window-order.log) ·
  [Rejected check](../../../.orchestrate/evidence/CLOUDS/WP19/merged-cadence-retry.log)
- Once the panel was available, the next check recorded three valid arms. The fourth had no occlusion,
  but drawable 1473 had a game submission and no OS presented-time row inside the measured interval.
  This incomplete witness now restarts the whole default series. The rejected trace and its unmatched
  submission remain available for review.
  [Incomplete witness](../../../.orchestrate/evidence/CLOUDS/WP19/cadence-20261125T195654.460494Z/03-10ms-1x/witness.json)
- The reviewer found another before-call loss that took its place from a later request. The analyser now
  uses the joined drawable's request outcome when the request had already been dispatched. An elapsed
  opportunity can still supply evidence of a skipped callback, late request or refusal. The first, later
  and reviewer series replays preserve every OS loss time and stall length. The first-series accounting
  reaches the same six decisions, and the Mac platform rows carry the corrected places.
  [Replays and accounting](../../../.orchestrate/evidence/CLOUDS/WP19/request-attribution/README.md)

## WP20 quiet wind series

The release V1 game on `bea780010a58` held by both paired limits in all five
cloud conditions on the M3 Max built-in 120 Hz display. The OS presented-time
witness covered all eleven measured intervals. The independent audit
reproduced each lost refresh and stall. The 10 m/s run lost one isolated
refresh between loss-free controls. The other four cloud runs lost none.
The four clouds-absent losses are in the
[Mac runtime log](../PLATFORM-RUNTIME-MAC/LOG.md#refreshes-lost-with-clouds-absent-in-clouds-wp20).
[Series and audit](../../../.orchestrate/evidence/CLOUDS/WP20/hold-20261125T224406.456981Z/README.md)

## WP8 World light

The optional overlay carries cloud RGB in-scatter and transmittance into ATMOSPHERE's
diffuse and reflection products. Clouds keep borrowing the clear sky for their own
ambient light. The incident meter now uses the Sun path at its metering point when
World light is declared. The display smooths gain through the clear handover while
the meter continues to report physical illuminance. Legacy aerial transport scales
its solar in-scatter where the scene has no view volume.

Metal and Chrome fixed views reproduce neutral overcast daylight and directional
reflections under broken weather. The Metal retake resolves the exposure steps in
the coverage sweep. The apparent hard edge follows the authored lookout geometry.
The paired 1440p Metal record compares World light against Sky alone and the WP7
reference and times the overlay, diffuse projection and reflection mips by name.
[Qualification and limits](../../../.orchestrate/evidence/CLOUDS/WP8/README.md)

### WP8 review rework

A transparent overlay now retains the original diffuse and reflection arithmetic.
The matched Metal noon valley images agree for every pixel. The incident meter keeps
local shadow and lux, while display gain uses an open horizontal reference with a
bounded diffuse correction. The 1× Metal retake shows the shadow and haze moving
across the valley without the exposure rebound. Fixed daylight and broken reflections
were inspected again on Metal and Chrome.

The visible layer and overlay share the clear-sky hemisphere integral. Coarse
procedural and placed samples use the profile's detail mean through the shared
erosion functions. A settled overlay sleeps with its diffuse and reflection
passes, then refreshes on a changed camera in the Metal timing test.

The 1440p record now includes Off, Sky and World light at the same view. The
validator checks the retained record and fresh timings, and requires an investigation
for each triggered pass. The repeat series documents timing variability.
[Rework qualification](../../../.orchestrate/evidence/CLOUDS/WP8-rework/README.md)

### WP8 clear sunset

A transparent overlay follows the ordinary incident meter as the Sun changes.
It carries exposure history only while finishing a handover from cloud cover.
The small Metal scene compares same-submission exposure words and pixels over
three light levels. In the cooked valley's realtime sunset, Sky and World light
reach the same exposure and identical endpoint pixels, with adaptation inactive
throughout both runs.
[Metal sunset and coverage evidence](../../../.orchestrate/evidence/CLOUDS/WP8/clear-exposure/README.md)

## WP9 Weather controls and sky motion

The native panel, Chrome and parameter files share a typed control declaration.
Weather targets enter through the authoritative tick. The Internal field overlay
reads the prepared weather, placement, Sun-path and layer fields. At the same
held tick the sky returned exactly after switching the overlay off on both
targets. The 1440p Metal record pairs all four presets at noon and a 10° Sun
with clouds absent and documents the triggered cost comparisons.

Both ends of eleven available sky knobs passed on Metal with the same
authoritative state and byte-identical weather columns, and without creating GPU
resources. WP9.7 also includes two cadences for cloud Ground, whose producers
belong to WP14. WP16.7 owns their knob proof. Stationary controls at the same
yaw as the low-Sun pan show much of the same lower cloud detail on both targets.
Chrome shows extra smearing at cloud edges during the pan, and the motion items
remain open. The work stays on the builder branch. [Target evidence](../../../.orchestrate/evidence/CLOUDS/WP9/README.md)

The planner revision on main limits WP9.7 to the eleven sky knobs. The
post-rebase Metal check passed both endpoints for each knob. Cloud history
applied its declared reset, the weather state and physical columns stayed
identical, and the GPU creation ledger recorded no new work.
[Metal evidence](../../../.orchestrate/evidence/CLOUDS/WP9/revised-knobs-metal.log)

The cloud composite now filters sky transport at render pixel centres.
Low-Sun pan comparisons show smaller differences at the newly revealed
edge on both targets. The six TAAU retakes per target passed visual review
and both cuts and profile changes reset for one submission. The controls,
fixed field views and 1440p cost replay were repeated. Chrome and the
same-endpoint Metal readback restored the ordinary sky byte for byte.
[Retake evidence](../../../.orchestrate/evidence/CLOUDS/WP9/filtered/README.md)

The cloud resolve interpolates current sparse samples and reduces history
weight where the projected position or opacity changes. A turn across a
refresh block or a coverage or type update uses a full trace. Portable Metal
TAAU retakes at requested strides 2 and 4 preserved cloud contours through
the pan. The preset filled in through intermediate frames. The cut and layer
profile change each reset history for one submission. The 1440p range replay
passed. [Sparse refresh evidence](../../../.orchestrate/evidence/CLOUDS/WP9/sparse-refresh/README.md)

World light now bounds the exposure residual around the current meter.
The seven Metal control sweeps retained daylight detail. Field diagnostics
draw after reconstruction. The first restored Chrome submission matched
the ordinary sky byte for byte, and the held-host Metal check also passed.
In settled views, sparse resolve carries a texel through its refresh cycle.
Metal captures at 960×540 and 1920×1080 preserved the detached cloud at
the return to stride 4. [Target evidence](../../../.orchestrate/evidence/CLOUDS/WP9/review-fixes/README.md)

Rapid solar edits now refresh the whole World light cube in one
submission. The cube carries absolute in-scatter, so mixing strips lit
at different times made the foreground flash at dusk. The fair and
broken portable Metal sweeps retain the dusk transition across
consecutive submissions. Valid Sky and Shapes profiles can also be
replaced during setup. Their public descriptors match those of a fresh
contribution using the replacement profiles.
[Solar sweeps and setup proof](../../../.orchestrate/evidence/CLOUDS/WP9/dusk/README.md)

## WP10 noon relief parked

- 2026-11-26 Lead, after WP10 stopped at the three-look limit on weak noon relief (the congestus core and the
  mediocris twin turrets, on Metal and in Chrome): park, don't push. "The bar is the look of shipped high-end
  games, and a high Sun flattening broad lobes is plausible." Planner: WP10.1 and WP10.4 excuse the weakness by
  name, so WP10 closes on the light retained at `63f4e85794fe`. [Risk 14](DESIGN.md#risks) records it and what
  WP10 ruled out. New WP21, after WP17 and before WP12, takes the relief up. No mechanism or interface changed.
- 2026-11-26 Design review of the parking: four Must Fix, all confirmed by the lead. WP21 moved last, after
  WP12, with new WP21.5 for the finished views; the waiver names two shapes at noon; WP21.4 records cost at the
  noon Sun, before and after; WP21.1 and WP21.3 judge by the cues alone. [Risk 14](DESIGN.md#risks) carries
  all four. [What changed for each finding](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-26-noon-relief.md)
- 2026-11-26 Second design review of the parking: three Must Fix, all settled; last round, so no review follows.
  WP21 is out of the done-when file and the plan, so the module finishes at WP12, and
  [the noon-relief follow-up](DESIGN.md#the-noon-relief-follow-up) holds its work for the lead to schedule, with
  a motion check under MetalFX and a cost question asked of each Sun. No mechanism or interface changed.
  [What changed for each finding](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-26-noon-relief-2.md)
- 2026-11-26 WP10 ended `NEEDS_CONTEXT`: its finished gallery shows two more shapes flat at noon only, the
  upper left lobe of congestus-forked and the merged head and middle lobe of fair-head-tail, outside the two
  named exceptions. Lead: the same cause as the core and the twin turrets (diffuse sunlight into broad lobes
  at a high Sun), not four defects; excuse noon relief on the broad lobes of any shape whose 10° view passes,
  and have the follow-up (the lead's "WP21") fix all four and any other shape with the cue to the bar of
  shipped games, without holding up WP12 or the module's close. Planner: [risk 14](DESIGN.md#risks), WP10.1,
  WP10.4 and WP12.9 now go by the cue, and [the follow-up](DESIGN.md#the-noon-relief-follow-up) answers for
  every shape WP10's evidence names. WP10.2 to WP10.5 stand as proved. No mechanism or interface changed.
- 2026-11-26 Design review after the widening: one Must Fix, settled in
  [the follow-up's line 1](DESIGN.md#what-the-follow-up-must-show). Moving congestus-forked and fair-head-tail
  into line 1 had left the affected shapes judged at noon by relief and edges only, so a remedy could restore
  a crease and lose the shape. Line 1 now judges its noon stills by two lists, the relief cues and lines 1 to
  4 of WP10.1's list (recognisable with its whole outline, in one light with its family, base on the shared
  level, no box, seam, voxel step or filtering band), and Chrome's line 3 asks for both. Took the suggestion:
  lines 1 and 2 link WP10's complete 48-view gallery, `WP10/parked-metal/`. No item, mechanism or interface
  changed, and the lead's decision of 26 November stands.
## WP10 Library use distance

The held gallery and fair-sky views now exercise the accepted library and growth track through the ordinary cloud
trace. Full placed share removes procedural heaped cells. A local Sun-column march restored low-Sun relief on
Metal. The independent noon retake still found curved bands on the mediocris ridge and weak relief on the
congestus core and mediocris twin turrets. The sky remains on the builder branch.

The matched 1440p Metal device profiles counted thirteen admitted volume forms throughout the timed arms and
recorded R8 and BC4 bytes for both stacks. [WP10 target evidence](../../../.orchestrate/evidence/CLOUDS/WP10/README.md)
Documented review observations and remaining work are in the [handoff](../../../.orchestrate/evidence/CLOUDS/WP10-handoff.md).

The lead reopened placed-cloud lighting inside WP10 on 26 November. Tighter steps and a temporally rotated
blue-noise offset both left the noon ridge bands in the same places. Separate Metal captures located the bands
in the Sun-driven diffuse term. The retained light uses the broader Sun-path column for high-Sun diffuse
transport and keeps the local beam. A filtered density probe keeps surface relief. Near a low Sun, the shaded
flank now agrees with the neighbouring clouds while the forward rim remains visible.
[Metal lighting controls](../../../.orchestrate/evidence/CLOUDS/WP10/lighting-controls/README.md)

The broader column alone still gave flat lower lobes. The filtered density correction and the final stronger
local-depth response also left weak noon relief on the congestus core and mediocris twins. The one-sided
probe gave brighter relief but added a chain of pale marks across the core. The independent retake found no
regular bands in the final local-depth trial and rejected its flat lower faces. The retained checkpoint keeps
the filtered response and the lower-Sun flank correction. The three-look limit leaves WP10.1 and WP10.4 open.
[Noon comparisons](../../../.orchestrate/evidence/CLOUDS/WP10/lighting-controls/daylight-comparison.png)

The growth retake qualified both speeds and all ten key boundaries. The settled 8× sky, the six mixed stills,
the four full-share stills and the shade control passed independent inspection. The paired 1440p Metal record
observed all thirteen volume forms throughout both visible arms. WP6's focused Metal and Chrome checks passed,
and independent comparison found its accepted fixed lighting, shade, overlap and tower cues.
[Growth](../../../.orchestrate/evidence/CLOUDS/WP10/qualification-growth.md) ·
[Fair sky](../../../.orchestrate/evidence/CLOUDS/WP10/qualification-fair.md) ·
[Cost](../../../.orchestrate/evidence/CLOUDS/WP10/qualification-cost.md)

With risk 14 in force, the retained light was checked on rebuilt Metal and Chrome captures. WP10.4 passed
the current checklist. Eighteen Chrome WebGPU submissions reported both R8 stacks resident and agreed with
Metal in the shape, mixed sky, full-share and shade views.
[Chrome proof](../../../.orchestrate/evidence/CLOUDS/WP10/qualification-chrome-parked.md)

WP10.1 has two noon findings outside risk 14's named shapes. At both heights, the upper-left face of
congestus-forked reads as even grey despite the visible crease between the forks. The head and adjoining
middle lobe of fair-head-tail merge into one grey face. The 10° Sun separates both shapes' lobes.
The plan holds the retained light, so the findings go back to the lead before the gallery can pass.
[Forked crops and receipts](../../../.orchestrate/evidence/CLOUDS/WP10/qualification-forked.md) ·
[Head-tail crops and receipts](../../../.orchestrate/evidence/CLOUDS/WP10/qualification-head-tail.md)

The revised risk 14 rule covers all four noon findings in the retained 48-view Metal gallery. At the same
eye heights, the 10° views distinguish those lobes, and all twelve shapes pass the full low-Sun checklist.
The noon views pass the outline, shared light, base and edge checks. The retained Chrome proof meets the
same rule on its three representative shapes. Growth, fair-sky and cost evidence carry forward from
their target runs. [Metal gallery proof](../../../.orchestrate/evidence/CLOUDS/WP10/qualification-gallery.md) ·
[Chrome proof](../../../.orchestrate/evidence/CLOUDS/WP10/qualification-chrome-parked.md)

The review repair keeps a hash-selected cell's palette fixed by its authored profile and uses the model's
per-slab scale limit for both march bounds. In the reported full-share ramp the same cell and source survive
the return to full share, with the optical-depth change halving as the step halves. The shallow-profile retest
encloses the occupied top at 3,281.20 m with a ceiling of 3,419.24 m. Fresh Metal and Chrome stills, Metal
growth and fair-sky motion, and the paired Metal cost check cover the original five items on the repair.
[Review repair and target receipts](../../../.orchestrate/evidence/CLOUDS/WP10/review-repair/README.md)

## WP14 broken-cloud shaft parked

- 2026-11-26 Lead, after WP14 ended `BLOCKED` with `needs_context` on the shaft below broken cloud (WP14.6,
  WP14.9): park the one cue, as WP10's noon relief was, and move it to a later work package that blocks
  nothing. Planner: WP14.6 and WP14.9 name the limitation, [risk 15](DESIGN.md#risks) records it, and new
  WP22, last, after WP12, takes it up. No mechanism or interface changed.
  [What changed](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-26-broken-cloud-shaft.md)
- 2026-11-26 Design review of the parking: four Must Fix, all settled. New WP22.8 holds a changed broken
  preset to WP7.1's broken sky; WP14.6 and WP14.9 judge the kept broken-preset views by every line but the
  shaft's; WP22.1's controls are judged by what each takes away, and WP22.4 claims lines 1 to 4; WP22.2
  follows the shaft in motion under TAAU in Chrome. No mechanism or interface changed.
  [What changed for each finding](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-26-broken-cloud-shaft-2.md)
- 2026-11-26 Second design review of the parking: three Must Fix, all settled; last round, so no review
  follows. WP22.8 judges every preset whose cloud WP22 changes by WP7.1's words (overcast and fair as well as
  broken, since type-table rows are shared), and judges broken's banks whole, not their tops and bases. WP22.2
  lets a moving shaft fade or end while its opening stays open where the frames show the cause, and WP22.4
  judges MetalFX motion by the same four lines. Took the suggestion: risk 15 calls WP14's six views the
  selected stock views. WP14's items are unchanged. No mechanism or interface changed.
  [What changed for each finding](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-26-broken-cloud-shaft-3.md)
## WP14 Valley mist, fog and low cloud

The V1 valley supplies the measured terrain surface to Ground. The ground band extends the Sun's path
through condensate and keeps surface visibility separate. The near coefficient pass lends the view volume
extinction and light at its jittered sample. The far trace and sky overlay use the same density and solar
kernel. The cloud transport model now uses the beam and two streams.
[Metal correctness probes](../../../.orchestrate/evidence/CLOUDS/WP14/CORRECTNESS.md) ·
[Metal 1440p timings](../../../.orchestrate/evidence/CLOUDS/WP14/COST.md)

The Metal and Chrome captures show mist pooling below the ridge and the polished sphere losing its blue
reflection through the fog edge. The broken-cloud takes show a bright pool and broad glow, with the shaft
reaching into the mist still unproved on either target. The accepted target evidence and open findings
are recorded in the [visual inspection](../../../.orchestrate/evidence/CLOUDS/WP14/VISUAL.md).

A full two-minute mist sweep passed on Metal, along with the 100 m walk, ten-second fog pan and mover
crossing. The elapsed-time previews retain their engine submission times.
[Motion receipts](../../../.orchestrate/evidence/CLOUDS/WP14/motion/selected.json)

The broken-cloud follow-up replayed the same Metal pose with Shade, Sky, World Light and Ground. The
diagonal in the haze becomes less distinct when the upper clouds are drawn, before mist contributes.
A renderer diagnostic kept the clouds' extinction and removed their source radiance, exposing the
shaft in that pose. The ordinary broken-cloud image still needs a legible shaft reaching the mist.
[Matched captures and diagnostic controls](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-follow-up/README.md)

The matched scene-linear Metal captures show that removing upper-cloud radiance raises contrast across
the edge in the sky and changes little below the ridge. Four fresh 1440p pairs on Metal and Chrome
show the same diagonal glow, cast light and pooled mist. The builder and a fresh reader could follow
no distinct shaft into the mist. The maturity record now includes the completed Metal motion series.
[Linear samples](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-follow-up/linear-luminance.json) ·
[Target inspection and inputs](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/README.md)

Closer 16° evening views show a distinct diagonal from broken cloud reaching the mist's upper edge
on Metal and Chrome. Chrome controls remove the diagonal with clear sky and expose its lit terrain
footprint with clear Ground. The diagonal still dissolves into the pooled light at the mist's upper
edge. Seven deeper and more diffuse mist profiles raised the lit pool on Metal and left that cue
unresolved. Localizing the bank made the footprint brighter and the narrowest takes developed a
blocky edge. The stock profile gave the clearest view.
[Closest target stills and mist controls](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/README.md)

Metal controls reduced the ground band's node spacing from 80 to 20 m horizontally and from 12
to 4 m vertically. Mean absolute luma change at the shaft and landing stayed below one SDR level
in both poses. Suppressing the mist's diffuse solar component darkened the surrounding pool and
left its broad shape. Staggering two library clouds along the Sun direction narrowed competing
bright patches. Adding a local bank concentrated the landing without preserving the diagonal
through the mist. These controls used scratch builds.
[Sampling and aperture comparisons](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/README.md)

A depth-clipped Metal probe sampled the local mist source before view integration. The close view's
adjacent source peaks occurred at different distances, 4.05 km at image row 710 and 2.25 km at row
760. Row 660 had no occupied mist samples in the probed range. Eight ordinary captures framed the
far peak directly and still showed a shallow band of light. The stock render and authored selections
are in use.
[Scene-linear probe and peak views](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/README.md)

A scene-linear Metal probe mapped mist extinction and Sun-path optical depth at nine altitudes
for seven Sun positions. Some stock openings crossed occupied mist over several successive
heights. Fourteen ordinary Metal captures aimed at the ranked openings still showed pools or
horizontal bands. The probe shader stayed in scratch.
[Atlas, pose selection and target captures](../../../.orchestrate/evidence/CLOUDS/WP14/shaft-target-pairs/world-atlas/README.md)
Three fixed Chrome WebGPU captures reproduced the Metal pool and band shapes at matching poses.

WP14.6 and WP14.9 pass the revised inspection. The six retained broken-preset pairs
preserve light in shaded ground and smooth edges in the lit mist. A ridge shaft remains visible
where framed. The bright pools and strips inside the mist under cloud openings are the
documented risk 15 limitation assigned to WP22.
[Metal and Chrome inspection](../../../.orchestrate/evidence/CLOUDS/WP14/VISUAL.md)

The WP14 review repair extends the ground band's height to clear all configured fog, including
fog on terrain above the receiver. Metal agrees with the headless query through the original
96 m boundary and the actual top, and the near medium distinguishes deeper fog above 96 m.
The revised paired cost record includes the four view-volume history textures and both upper
phase buffers, with the shared coefficient texture counted once.
[Sun-path proof](../../../.orchestrate/evidence/CLOUDS/WP14/REVIEW-SUN-PATH.md) · [Cost](../../../.orchestrate/evidence/CLOUDS/WP14/COST.md)

## WP15 Far mist and low cloud

Ground marches once per 2×2 block and stores a transport stop at every render pixel's depth.
The late effect has scene depth and lacks a scene-motion lease, so Ground uses the design's
full-trace fallback. The low deck shares the weather columns, shape erosion, Sun term and
distance weights between the trace and view volume.

Metal verifies the bank depth matrix, the mover and cut, and byte equality for the retained
no-Ground scene. Metal and Chrome show clean dawn-mist edges and complete the 240 m handover.
The 5° mesa controls show ridge shade entering the far mist.
[Correctness](../../../.orchestrate/evidence/CLOUDS/WP15/CORRECTNESS.md) ·
[Visual inspection](../../../.orchestrate/evidence/CLOUDS/WP15/VISUAL.md) ·
[Metal costs](../../../.orchestrate/evidence/CLOUDS/WP15/COST.md)


The surveyed 40 m view at 5° on Metal shows cloud shade darkening the mist. Matching
fair, clear and dry controls trace the cloud shadow across the valley floor. The mesa
clear control preserves the separate ridge shadow in the mist.
[Shadow inspection](../../../.orchestrate/evidence/CLOUDS/WP15/continuation/SHADOW.md)


The low deck reads Sun depth on the cloud height grid and adds only the ground band's fog
depth. This removes the repeated summit bands. The new V1 profile retains the level base
and gives the lit deck visible relief. Metal and Chrome show the mesa's soft cloud margin
and a continuous climb through the base and top. Inside, surveyed surface texture fades
over roughly 20 to 53 m. The cost pair was rerun at the same 1440p Metal dawn camera.
[Metal deck](../../../.orchestrate/evidence/CLOUDS/WP15/continuation/DECK.md) ·
[Chrome mist and deck](../../../.orchestrate/evidence/CLOUDS/WP15/continuation/CHROME.md)


The WP15 review repair keeps elevated-cloud samples in the trace with active ground rows.
Metal replays at three altitudes preserve the upper sky when mist is enabled, and the
no-Ground control matches the starting frame byte for byte. The 65×37 resize probe reads
all 2,405 pixel stops. Ground declares its fixed layer scale. A combined low deck and
placed-volume probe checks the query, trace and sky overlay under portable Metal limits.
The mist-far validator covers the retained and fresh three-arm cost records and rejects
missing arms, trace data and investigations.
[Review repair evidence](../../../.orchestrate/evidence/CLOUDS/WP15/review-repair/REPAIR.md)


Ground selects the four-stop trace for the whole profile, including a directed cloud with
clear ground rows and zero procedural coverage. Metal readback keeps the far pixel's
transmittance as its neighbours move in front of the placed cloud. The Mac extent worker
prepares the larger trace and history targets with existing pipelines. The switch records
zero pipeline creations and the first grown frame has all 2,405 fresh surface stops.
[Review repair evidence](../../../.orchestrate/evidence/CLOUDS/WP15/review-repair-r2/REPAIR.md)

With clear Ground rows, a ray free of surfaces inside or behind the elevated cloud band
uses the Sky march. Sky pixels interpolate the original depth taps, and opaque pixels use
the stop at their own depth. The cooked valley's Clear Ground frame matches its
pre-WP15 Mac Metal capture at all 921,600 RGBA bytes. The public contribution list
forwards both resize hooks and slices the replacement handles in member order.
[Clear Ground and resize evidence](../../../.orchestrate/evidence/CLOUDS/WP15/review-repair-r3/REPAIR.md)

## WP15 diagnosis

- 2026-11-27 Planner, after four failed reviews, three on WP15.1. The plan was at fault. Every inspected item
  passed each time and every fix held. [The diagnosis](../../../.orchestrate/evidence/CLOUDS/WP15-diagnosis.md)
  holds the reasons, what each review found and the notes for the builder.
- WP15.1 was an open claim, so each review tried a new case, and its byte clause was read as covering a Ground
  scene with no mist, which a stop for each pixel and a full refresh cannot meet. The builder's answer, a stop
  mode that follows the fog amounts, is where review 4's second finding came from.
- The design gains three paragraphs in [the visible layer](DESIGN.md#the-visible-layer): the profile alone
  decides whether a texel keeps stops; a sky pixel composes whole-ray stops and never one that ended on a
  surface; and the layer follows the scene's extent.
- WP15.1 before: "The trace marches each ray once over the design's interval and keeps a stop at every pixel
  depth in its texel. [the three-depth bank cases and the nearer pixel]. Under a cloud band that clears all
  geometry, with no ground condensate, the composed frame holds the same bytes as before this work package."
  Now: the march, the bank cases and the nearer pixel, for a profile with Ground.
- WP15.14 is new: what a pixel composes in a Ground profile, as two named cases, with a question on whether
  the weather state can change the stop mode. WP15.15 is new: the byte clause, for a scene without Ground.
- WP15.16 is new, an inspection: the clouds overhead look the same with Ground declared. It replaces the byte
  comparison of a Ground scene.
- WP15.17 is new: growth of a Ground scene and the resizes it must leave alone, as six cases. The growth hook
  had no ruling and three reviews found a regression beside it;
  [ruling 9](../ARCHITECTURE.md#seam-rulings-for-clouds) now states it.
- WP15.4 to WP15.13 are unchanged. PLAN.md gains one assumption, that a Ground scene pays the full-refresh
  trace at every fog amount, and WP14's note shrank to its review link, WP14 being Done.

## Design review after the WP15 diagnosis

- 2026-11-27 Planner, after [the design review at `422b93da8`](../../../.orchestrate/evidence/CLOUDS/design-review.md),
  which asked for six changes to WP15's items. Each is settled in the files; none needed a change of scope.
- Finding 1, the far-mist toggle could not show a hole in upper cloud. WP15.16's pair was taken from 40 m,
  1,100 m below the cloud. It is now taken from inside the overcast layer, on a sightline that meets cloud
  nearer than 500 m and passes no far mist, and point 5 of the list judges it. The 40 m views keep the edges
  and the ridge. [The handover](DESIGN.md#condensate-that-meets-the-ground-mist-fog-and-low-cloud) says the
  weights divide every condensate, upper cloud included.
- Finding 2, WP15.14 case 2 expected the sky pixel's own ray. It now expects the interpolation of the sky
  stops alone, with renormalised weights, compared with what composition wrote.
  [A pixel of sky](DESIGN.md#the-visible-layer) gives the review's 0.2, 0.8 and 0.35.
- Finding 3, the render thread was counted only at the switch. WP15.17 case 2 now counts it from the call
  that collects the worker's inputs to the end of publication, and [the scene's extent](DESIGN.md#the-visible-layer)
  and ruling 10 say the contribution hands over a job and makes nothing in that call.
- Finding 4, a directly attached member had no case. WP15.17 has seven cases: case 4 is the list, resized, and
  case 5 the same member attached directly, refused, both on the worker's route and both as before WP15.
  Ruling 10 states the two outcomes.
- Finding 5, no item told a steady cloud's reactive coverage from its opacity. WP15.18 is new: zero on a
  steady opaque sky pixel with valid history, the opacity after a cut, and above zero where the
  transmittance moved. The design's rule has its own paragraph, **Reactive coverage of a sky stop**.
  The Ground resolve as merged writes each stop's opacity in every frame, which is what the builder replaces.
- Finding 6, WP15.15 compared bytes alone. It gains a second case and a check: the Sky selection's layer
  textures hold one stop a texel, in one array layer, where the Ground selection holds four.
- The suggestion is taken as point 2 of WP15.16's list: the fair cloud's lobes and base keep their relief
  in the stills already captured.
- PLAN.md gains one assumption: from inside upper cloud only the mist toggle is inspected.

## Second design review after the WP15 diagnosis

- 2026-11-27 Planner, after [the design review at `abb6dc027`](../../../.orchestrate/evidence/CLOUDS/design-review.md),
  which resolved five of the six earlier findings and asked for two changes to WP15.18. Both are settled in
  the files, and neither changed the scope. This was the last round, so each fix was checked against its
  finding here.
- Must Fix 1, a cut could not show the cloud's reset write: on a cut the sky writes 1 and the mask takes the
  larger value. WP15.18 now reads every case in a frame with no cut, where the sky writes none. Case 2 resets
  the layer's history alone and reads a pixel whose opacity is between 0.25 and 0.75, so a missing write reads
  0, a write of 1 reads 1 and neither is the opacity. The design says the mask is the larger of the two and
  that the sky's write on a cut stays.
- Must Fix 2, a resolve that compared the same screen position and wrote 1 for any difference passed all three
  cases. Case 3 now holds the coverage to the opacity times the size of the move, below the opacity. Case 4 is
  new: an unchanged cloud's edge carried by the wind writes under half of what the same position's difference
  would. The question asks which history the resolve reads and how it weights the difference.
  [Reactive coverage of a sky stop](DESIGN.md#the-visible-layer) states the product, where the history is
  read, and the review's 0.2, 0.8 and 0.6 beside a partial change of 0.12.
- WP15.18 before: "[...] writes reactive coverage only where the cloud changed. Three cases [...] (2) At the
  same pixel in the first frame after a cut, it is the cloud's opacity there. (3) At a sky pixel where the
  cloud's transmittance has moved from the history's by more than the test's stated step, with the camera
  still and the history valid, it is above case 1's tolerance." The review made no suggestions.

## WP15 diagnosis repair

Ground uses one full trace at every fog amount. Opaque pixels compose their own depth stops and sky pixels
interpolate whole-ray stops. Sky reactive coverage follows the cloud's reprojected history. The frame host
keeps legacy secondary-only resize admission and combines secondary preparation with Ground growth when needed.

Metal verified the 15-item package's depth, reactive coverage, one-stop Sky byte comparison and resize cases.
T2 captures on Metal and Chrome support the mist and deck inspections. The 1440p Metal cost record was taken
under shared load. [Builder proof](../../../.orchestrate/evidence/CLOUDS/WP15/diagnosis-repair/PROOF.md)

## WP15 Fair cloud relief

Scenes with a sky overlay now use the existing display adaptation when the view volume is present.
The local incident reading still includes cloud shade. On Metal the 35° Ground view retains
the sunlit lobe's gradient on portable and Apple Tile, and both also pass at 30°. The Apple TAAU
pan retains the cloud edge, the in-cloud mist toggle matches within one display code per channel,
and the fixed portable Sky sample matches all starting RGBA bytes.
[Metal inspection and byte comparison](../../../.orchestrate/evidence/CLOUDS/WP15/relief/PROOF.md)

## WP15 World light compatibility

The Ground profile explicitly requests the display adaptation with a view volume. The same declaration
selects the exposure pipeline and the graph's exposure history. On portable Metal, World light without
Ground matches the pre-WP15 control at 320×180 and 2560×1440 with a 60 km atmospheric view volume and a
matched submitted warmup. The 30° and 35° Ground relief and exact Sky checkpoint pass again.
[Metal and Chrome proof](../../../.orchestrate/evidence/CLOUDS/WP15/exposure-scope/PROOF.md)

## WP15 Elevated cloud handover

Ground now contributes elevated cloud and placed volumes to the atmospheric view volume by distance, independent
of the terrain-height test for distant deck lighting. The near volume and the far trace use the same coarse source
through the handover. Metal readbacks at a 120 m opaque stop show occupied near cells and unit fresh trace
transmittance with and without a ridge behind the stop. The clear controls have zero near extinction.
[Target proof](../../../.orchestrate/evidence/CLOUDS/WP15/near-handover/PROOF.md)

## WP15 Terrain-independent cloud extinction

The view volume, cloud trace and sky overlay now take a cloud's density from the weather field without a
terrain-height classification. The shared billow and bank shape apply to both the coarse and full density.
The ground band still supplies terrain visibility and fog optical depth for illumination.
A Metal regression holds the weather and a 3,500 m opaque stop fixed and raises a ridge behind the camera
across the bank's base. Fresh transmittance is identical at every stop in both the lowland and inside-cloud views.
[Target proof](../../../.orchestrate/evidence/CLOUDS/WP15/terrain-independent/PROOF.md)


### WP16 mist through a day and variable haze

Ground now uses the valley's committed solar clock and weather controls. The Mac panel,
Chrome page and parameter files share the Ground declaration. The view volume and far
transport use the same twilight mist lighting, with the dark-side source limited by
the sky above that bearing.

Metal and Chrome captures verify the calm, overcast and 10 m/s nights, and both targets'
haze range and sweep. Metal checks verify the live Ground edits, cadence isolation and
the spectral exponent's separation from weather queries. The paired 1440p Metal cost
record retains the named passes, resources and tripped-wire observations.
[WP16 proof](../../../.orchestrate/evidence/CLOUDS/WP16/PROOF.md)

### WP16 review repair

The installed route now publishes its held or running Sun to Ground weather.
The held-noon Metal route stayed dry past 600 ticks. The running route gained
mist by dawn and cleared by mid-morning, in the submitted view and the committed
weather query. The headless point agrees. Twilight limits the whole mist source
against the sky at its bearing. At the review's low camera the +2° mist is warm
and below the adjacent sky. Reconstructing neighbouring ray directions at the
receiver's stop removes the alternating rows in the Metal and Chrome crops.

The paired 1440p record now measures clouds absent at all three rates with the
same Sun and haze. The pass comparisons report dry and occupied timings,
occurrence counts and unresolved causes. The WP15 reference stays beside them.
[Route, visual and cost evidence](../../../.orchestrate/evidence/CLOUDS/WP16/repair/PROOF.md)

- 2026-11-27 Planner, after main's `cross-target` check failed at `ff10e3295` (last pass `20227abd8`). WP16's
  `dd16512b7` made `examples/v1-game/examples/cloud_cost.rs` call `set_cost_solar_sweep` on every target, while
  `examples/v1-game/src/host.rs` declares it only for macOS with `proving`; it is the one error for Linux and for
  Windows. New WP11.11 holds the fix and the type-check, first in WP11, the next work package. No design change.
  WP15 is Done, so its plan note left `PLAN.md`: the eighth risk's fixes for a handover showing in WP15.4 or
  WP15.13, and [the diagnosis](../../../.orchestrate/evidence/CLOUDS/WP15-diagnosis.md)'s three things to build.

### WP11 portability checkpoint

The workspace checks again for Linux and Windows. The clouds-off mist-day cost
example on Mac recorded the same 71 sample ticks and solar hours as WP16.8.
[WP11.11 target evidence](../../../.orchestrate/evidence/CLOUDS/WP11/portability.md)

## WP11 Sea, reflections and a fog bank ashore

The water example selects the cloud contribution, uses its own map for Ground
and passes the surface's depth to the following cloud passes. The render
graph names the final depth and colour writers separately for reconstruction.
The lent Ground chart bindings fit the portable WebGPU uniform limit.

Metal verified the selection, water stops, Sun factor and reflection ordering.
Submitted stills and elapsed-time sequences cover sea shade, the moving craft,
the bank reaching the island, and steam mist at the lake. Hardware Chrome
passed the first frame, all noon sea views and the Ground inspection.
The paired 1440p Metal pass sums under shared load were 22.11 ms and 63.46 ms.
The fresh timing and the tripwire investigations are in the evidence.
[Capture and check records](../../../.orchestrate/evidence/CLOUDS/WP11/README.md).

### WP11 review repair

The water receiver reads the directional reflection overlay. Metal
isolates the direction lookup and Chrome swaps reflection mip zero just
before the water draw while holding the scene inputs. Ground republishes
accepted lake stages on the existing lattice. The render request carries
the stage and Sun together so frames in flight keep their own inputs.
The fixed weather step reads the rendered Sun. The lake's resolved near mist retains its
wisps in a same-Sun pair. The paired sea cost now derives each required
investigation from the measured frames and rejects missing entries.
[Target captures and checks](../../../.orchestrate/evidence/CLOUDS/WP11/repair/README.md)

### WP11 second review repair

An accepted Ground surface upload invalidates the sky overlay until a full
replacement submits. Chrome held the weather tick, Sun and camera fixed.
Raising and restoring the lake changed and restored both the overlay and
reflection mip-zero hashes. Each result matched a forced refresh at the same Sun.
[Held-stage readbacks](../../../.orchestrate/evidence/CLOUDS/WP11/review-repair/lake-light.md)

The sea cost record retains raw visible measurements from the preceding
comparable run. The archived 1440p Metal pair now reports the two missing
pass comparisons at identical trace work. Shared load leaves the cause
of the pass differences open for an isolated trace in the performance phase.
The replacement command and validator exercised the same comparison with a fresh pair.
[Metal cost evidence](../../../.orchestrate/evidence/CLOUDS/WP11/review-repair/sea-cost.md)

- 2026-11-28 Planner, unblocking WP17 after three looks on turrets failed on form. A heaped cell is now a
  cluster of puffs held near the camera in a weather volume, and a column's top may step at a heap's edge.
  New WP23 and WP24 build it before WP17, whose items are written again. Nothing on `build/clouds` at
  `aeb56f582` merges. [What changed and why](../../../.orchestrate/evidence/CLOUDS/WP17-unblock.md)

- 2026-11-28 Planner, after the design review of the puff form asked for changes (seven Must Fix findings).
  A heaped column's optical depth is taken over the whole line; the column form keeps it; the map holds the
  deck's column apart; a ray skips only what its own texels call empty; and the weather volume is filled a
  part a tick and read between two keys, 30 ticks late. New WP24.6 and WP25, and WP23.1, WP24.1 to WP24.3,
  WP24.5, WP17.4 and WP17.5 written again. No interface with another module changed.
  [What changed for each finding](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-28.md)
- 2026-11-28 Planner: four assumptions the owner has since settled left `PLAN.md` (the 2 s test aim, first
  principles, when builders start, and the lowered bar's tests); the note above lists them.
- 2026-11-28 Planner, after the review of those fixes asked for changes (five Must Fix findings, the last
  round; the script approves the design left here). The drawn sky is held to the states its products hold,
  the volume shows one shown tick, and the map's heaped part comes from the procedural column. WP24.1,
  WP24.2, WP24.4, WP24.5 and WP24.6 written again. No interface with another module changed.
  [What changed for each finding](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-28-2.md)
- 2026-11-28 Planner, unblocking WP23 after its stills kept a shelf, lenses and a cap. Every cue comes from
  the size of the puffs, so the design bounds a puff and firms a heaped cell's erosion. No item changed, and
  the builder goes on from `build/clouds` at `aa8d61a8d`. The 13 tests that stopped at 10 s were load.
  [Causes, revision, stills and the test record](../../../.orchestrate/evidence/CLOUDS/WP23-unblock/README.md)
- 2026-11-28 Planner, after the design review of that unblock asked for changes (three Must Fix findings).
  A cluster's interior depth is the deepest of its puffs' own depths, not the distance to their union's
  exposed surface. A cell's strength scales its profile before the erosion, so the heaped profile is all a
  heaped cell's density takes from the field and is what a voxel holds. A reader filters that profile,
  makes a density from each key and blends the two densities. WP23.1, WP24.1, WP24.3 and WP24.6 written
  again. Both suggestions taken. No interface with another module changed.
  [What changed for each finding, and the stills](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-28-3/README.md)
- 2026-11-28 Planner, started again on the same review after that revision had merged, with no reviewer to
  follow. Each of the three fixes was checked against its finding and holds: the worked figures (0.66, 0.5,
  0.34 and nothing; 0.5 against 0.66; 120 m against 240 m), the ten behaviours of WP23.1, the nine wrong
  readers of WP24.6, and the model at `aa8d61a8d`, which takes the deepest of the puffs' own depths and
  joins the deck by density, and still scales by the strength after the erosion, which WP23.1's tenth
  behaviour turns away. One sentence of the design changed for finding 2: the band between the volume and
  the column form blends two densities, as the two keys do. No item changed.
- 2026-11-28 Planner, after the design review of that revision asked for changes (one Must Fix finding, the
  last round). Each part of the weather volume now keeps an apron, its neighbours' nearest voxels at its
  own key ticks, and a reader filters within its own part alone, so a neighbour's write no longer shows
  early beside a face. WP24.1 and WP24.6 written again. No interface with another module changed.
  [What changed, the cost, the new assumption and the calculation](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-28-4/README.md)
- 2026-11-28 Planner, started again on the same review after that revision had merged, with no reviewer to
  follow. The apron rule was checked against the finding from stored keys, apart from the revision's own
  calculation, and holds: the review's sample reads 0.679 and 0.383 under the reviewed reader and the full
  core at ticks 59, 60 and 61 under the design's; no write moves any sample on its own tick; and the
  density at every sample is the blend the effect's reported key ticks and weight give. WP24.6's seventh
  case turns the reviewed reader away by 0.036 or more over its whole stated range. One clause of the
  design was added: the column bound in a band between two levels of the volume. No item changed.
  [The check and its figures](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-28-5/README.md)
- 2026-11-28 Planner, after WP23's review passed both items and failed on two rules no item held, and the
  design review asked for changes (four Must Fix findings). The puff form stands as it passed. The deck's
  erosion is its own under either form (new WP23.3), a cluster is fitted inside its cell (new WP23.4), a
  change from fair to clear at 60× is inspected (new WP17.6), and the bound and "drawn clear" are stated at
  centres and across the filters' reach (new WP24.7; WP12.8 and WP24.3 written again).
  [What changed for each finding](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-28-6/README.md)

## WP23 bounded puff revision

Part XXIII's radius and reach bounds keep each thermal a stack. Grouped
thermals and staggered root heights give the rounded base and billowed crown.
The cell strength scales the heaped profile before the shared density curve.
The column integrates the same uneroded curve over the clipped sphere chords.

The Mac passed all ten numerical behaviours and the unchanged turret tests.
The paired noon stills passed two locations and a six-age life strip in the
builder's inspection and a fresh visual read. [Tests, captures and inspection](../../../.orchestrate/evidence/CLOUDS/WP23/revised/README.md)

- 2026-11-28 Planner closed the four design findings. WP23 retains the deck probes and checks puff
  extents privately and through the public query. WP17.6 inspects a heap spanning a staggered update
  face. WP12.8 documents the clear-air guarantee for each contributing product.
  [Findings, changes and WP23 handoff](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-11-28-7.md)

- 2026-11-28 WP23 repair. The CPU model fits each whole puff cluster inside its cell’s radius
  and depth. The deck uses its own thickness and preserves the existing broken-bank erosion.
  The Mac query checks pass, including the original gap, the 121-cell bounds and the public extent
  witness. The builder and a fresh reader passed the final matched CPU stills and six-age strip
  under noon Sun and overhead sky fill. [Proof](../../../.orchestrate/evidence/CLOUDS/WP23/fit/README.md)

## WP24 Puff weather in the engine

The weather map retains the deck and heaped parts separately. The two weather-volume keys keep each part's
strength-weighted profiles and apron at their recorded ticks. The trace, its light samples, the Sun path, the
sky overlay and the medium coefficients read the same reconstruction. Both example games use puffs.

The Metal probes cover weather-map texel centres, the volume's lifecycle, the seven heaped-column cases and
the far column filter. The browser cases cover its submitted first frame and the lifecycle through a hitch
and graphics recovery. The paired Shade record measures 1×, 8× and 60× at 2560 × 1440 with capture off.
WP17 assesses the sky's appearance and WP25 assesses presented cadence.
[Build evidence](../../../.orchestrate/evidence/CLOUDS/WP24/README.md)

### WP24 review repairs

The weather-map pass now evaluates the deck and 32 bands of each contributing puff chord from
binned source geometry. A shipped map fill evaluated 262,144 texels on Metal and uploaded 7.7 MB
of sources. Its partial refresh evaluated 9,216 texels and uploaded 289 KB. The tests compare both
against the CPU model at the existing tolerances.

Retained volume keys now stage only the entering region of each keeper. The shipped volume
completed 91 consecutive submissions over 3,600 m at both 50% and 100% coverage, 40 m/s and 60×.
The reset probes reject early key blends. The placed footprint uses vertical trace rays and reads
the volume weight from the submitted shader inputs. Chrome observed three crossed turns between
consecutive submissions on the original device and both keys seeded on its replacement.

The capture-off Shade pair includes submitted work counts beside each pass's GPU timings. On this
Mac the weather map averaged 45.4, 94.9 and 134.5 ms at 1×, 8× and 60× under shared load. The
comparisons identify the GPU map integration for follow-up in WP25. The 8× ground-field increase
crossed the pre-puff comparison again. That arm measured 0.0792 ms with a fixed number of ground
texels per submitted fill, versus 0.0443 ms before puffs and 0.1893 ms in the first puff record.
The cost record calls for an isolated ground pass with matching slice values.
[Target evidence](../../../.orchestrate/evidence/CLOUDS/WP24/README.md)

- 2026-11-28 Planner revised WP17 and WP12 after the [CLOUDS design review](../../../.orchestrate/evidence/CLOUDS/design-review.md).
  1. WP17 owns capture-off submission records and a warmed, tick-driven replay for both cloud-life scenarios. WP17.4 follows each generation through its whole life. WP17.8 checks ordinary motion and requires a resolved realtime take when a gap also occurs with capture off.
  2. WP17.7 pairs the 2 m and 40 m away views with each 67% Apple cost arm at the same resolved extents, reconstruction and cloud settings. The gaps and outlines must survive at gameplay resolution for adoption.
  3. The volume contract, glossary and WP12.8 distinguish the 30-tick presentation delay from 15-tick key spacing. The public age bound on regular ticks is 45. After a hitch the contributing states give their actual ages.
  4. WP17.5 refreshes the fixture and investigations after the horizon decision. Its check compares the active far form and per-arm resource names and bytes with fresh measurements and exercises the pre-volume controls.
  WP12.9 also carries the horizon disposition into the maturity ledger so a deferred visual cue is visible at closeout.

- 2026-11-28 The [WP17 handoff](../../../.orchestrate/evidence/CLOUDS/WP17-handoff.md) used checkpoint
  `6baf8e2de183`, which carries the first-frame validator and cost record. The smaller 8× and 60×
  retakes still skipped 26 and 24 committed ticks respectively. The site strips located candidate
  lives, but the left candidate disappeared against a bank before its death could be judged.

- 2026-11-29 Whole-look revision after the lead's audit.
  - The [gameplay crops](../../../.orchestrate/evidence/CLOUDS/WP17/approved/gameplay-horizon-native-crops.png) show slabs on both far-profile arms. WP17 now judges the whole moving sky, then near, middle and far form, edge definition, noon and backlit relief on Metal and Chrome. The [form decision](DESIGN.md#wp17-cloud-form) sets one bounded trial in the shared weather field. A missed distance leaves WP17 open.
  - The [valley sunset](../../../.orchestrate/evidence/CLOUDS/WP24-review/mac-valley-sunset.png) showed only the atmospheric gradient. WP17.9 now exercises the cloud-enabled sunset presets and follows a fair crown into twilight. WP17.2 covers the same views in Chrome. Both use the [cloudscape inspection](DESIGN.md#cloudscape-inspection).
  - WP17.7 pairs appearance with the existing gameplay cost screen and density probes. WP25 owns presented cadence. WP12.9 links the qualified renderer's visual verdict at closeout.

- 2026-11-29 Planner revised the [WP17 form decision](DESIGN.md#wp17-cloud-form) after the [design review](../../../.orchestrate/evidence/CLOUDS/design-review.md).
  1. WP17.7 investigates a gameplay timing miss against matched clouds-absent runs. An attributable cloud overrun rejects the candidate within the two-attempt limit. An inconclusive shared-machine result accompanies a qualifying sky to WP25 for its quiet presented-cadence verdict.
  2. WP17.5 checks the form digest emitted by each saved and fresh sky arm against the one WP17.7 records with its visual verdict. This distinguishes changes to crowns and map fill even at identical resource sizes. The check also prints the fresh timings.
  The gameplay reference now opens PDF page 193. The sunset section identifies what the archived diagnostic flag measured and points to WP17.9’s matched production selections for the control.

- 2026-11-29 WP17 replanned after the [two failed branched clusters](../../../.orchestrate/evidence/CLOUDS/WP17/revised/README.md).
  WP17.10 now requires matched attribution on the unmerged renderer before a candidate. The
  [design](DESIGN.md#wp17-cloud-form) selects freeform plumes for a source defect and specifies
  separate remedies for sampling, handover and lighting losses. WP17.7 requires clean 67% GPU
  measurements at both heights. Candidate 2’s loaded 152.729 and 106.765 ms remain diagnostic.

- 2026-11-29 Planner resolved the three Must Fix findings from the [CLOUDS design review at `a03917010e49`](../../../.orchestrate/evidence/CLOUDS/design-review.md).
  1. WP17.7 compares clean 67% whole-frame medians with 8.33 ms at each height. Two 9 ms absent arms and a 9 ms candidate at 40 m record a baseline loss and allow a qualifying form to advance. A repeatable crossing caused by clouds at either height rejects it. WP17.5 receives the qualified digest and WP25 judges presented cadence.
  2. WP17.10 compares the direct eight-interval column and its source before erosion on the same bank rays. It then renders both with identical production far erosion to see whether filling a source gap accounts for the visible face. Horizontal filtering and the near/far blend retain their own controls.
  3. WP17.10 keeps the original pairs replayable on the diagnostic checkpoint. WP17.7 tests the predictions on the same subjects and rays using the candidate’s own controls. WP25.1 and its quality bar now require the production form WP17.7 qualified, whether it retains the puff source or uses a plume.

- 2026-11-29 Resolved Must Fix 1 from the [design review at `eb40504ed222`](../../../.orchestrate/evidence/CLOUDS/design-review.md).
  [WP17.7](DESIGN.md#gameplay-cost-wp177) now checks critical-path cloud time even when both
  clouds-absent arms exceed 8.33 ms. With two 9 ms absent arms, a 9 ms candidate with negligible cloud cost can advance. A 19 ms
  candidate with a repeatable 10 ms cloud trace fails even when 2 m passes. The same rule applies
  at 2 m. A repeatable cloud-caused rise from 7 to 9 ms still fails. WP25 judges presented cadence.

- 2026-11-30 WP17.7 retained WP17.10’s diagnosis and selected one candidate after the plume failed the horizon and cost screens.
  The owner judges the whole look first. The clean 67% bracket set the 1.00 ms cloud budget. [Decision and receipts](../../../.orchestrate/evidence/CLOUDS/WP17/local-volume-replan.md).

- 2026-11-30 Revised the plan for the four findings in the [CLOUDS design review](../../../.orchestrate/evidence/CLOUDS/design-review.md).
  1. WP26 now precedes WP17. Its only work before owner feedback is the unmarked Metal and Chrome gameplay clips. A no leaves the acceptance item open and ends the trial. Verified with orchestrate 3.4.0's scheduler and builder feedback rule that WP17 follows a completed WP26.
  2. WP17.7 now rejects a repeated cloud refresh that pushes a fitting GPU frame over 8.33 ms at either height, using its capture-off WorldLight brackets. The review's 30 ms refresh every hundredth frame fails even with a 0.85 ms cloud mean. WP25 keeps its sky-only display measurement.
  3. The local-volume rule now gives extinction in m⁻¹ from the model at the filtered footprints and retained keys for the view and Sun path. The far and handover probes compare partially transmitting segments against their expected optical depths and reject doubled extinction. WP12.8 carries that rule into the public guide.
  4. The three pass allocations guide engineering. The combined 1.00 ms limit and frame screen decide qualification. The review's 0.50 ms trace with 0.83 ms total cloud work and steady 8.03 ms frames passes the GPU screen.
  Took the WP17.5 suggestion so the fixture can identify the same production form across all five arms. The digest covers shared code, data and defaults. Each arm records its effective stride and light sample count separately.

- 2026-11-30 Resolved Must Fix 1 from the design review at `bffae7602dcc`.
  [WP17.7](DESIGN.md#gameplay-cost-wp177) keeps both GPU budgets and judges recurring cloud refresh peaks by presented cadence at the affected height.
  The smooth case passed and the recurring stall failed. [Calculated schedules and verdicts](../../../.orchestrate/evidence/CLOUDS/WP17/refresh-peak-cadence.md).

- 2026-11-30 Asked “Clouds WP26 first look: replan or accept? I recommend replan.” the owner answered “2 - replan” (WP26.2 User Feedback).
  The near crown retained depth at `3fab013c8`. The four tapering profiles and independent coverage decisions explain the pointed middle tower and detached horizon row. Local Sun-path refinement restored two sunset cores, while lower clouds kept their bands. [Rejected player views and lighting pair](../../../.orchestrate/evidence/CLOUDS/WP26/README.md).
  WP26 now builds banks from regional coverage and overlapping updrafts, and resolves in-bank sunlight at the visible lobe scale. WP26.1 judges the same six unmarked player views. WP26.2 takes a fresh owner decision on that digest before WP17 runs the capture-off qualification. [Mechanism and references](DESIGN.md#form-selected-from-shipped-skies).

- 2026-11-30 Revised the two acceptance criteria from the [CLOUDS design review](../../../.orchestrate/evidence/CLOUDS/design-review.md).
  1. Six matching clips and the builder's assessment of the whole sky, tower, horizon and sunset complete WP26.1 even with a recommendation to replan. The owner's fresh reply on those clips and their digest decides whether WP17 starts.
  2. WP17.7 uses the accepted seeded model to identify a resolved far shoulder and its neighbouring opening at each eye height. A wider shoulder may fill the archived gap. The old directions and distances remain available for defect replay. Partial transmission, handover weights, optical-depth comparisons and gameplay cost still decide qualification.
  Took both suggestions. The existing handover probe now samples a shoulder supplied by a neighbouring site, and the glossary explains how puff clusters and baked banks supply the same heaped profile.

- 2026-11-30 WP26.2, owner on the replacement: "I accept fair weather, let's keep working on the sunset. We want gorgeous sunsets". [Recorded question and reply](RECORD.json).
  Both fair pans on Metal and Chrome at `trial/clouds-wp26-replacement@628b0d2d3` go to the builder for merge and then to WP17 for cost qualification. The held sunset is the comparison for WP27. After WP25, WP27 has two attempts at most, the existing gameplay floor and budgets, a lead whole-look verdict and a separate owner decision. [Sunset design and inspection](DESIGN.md#sunset-lighting-wp27).

- 2026-11-30 Revised WP27 for the three findings in the [design review at `66ddfce49a28`](../../../.orchestrate/evidence/CLOUDS/design-review.md).
  1. WP27.2 times the full +3° to −6° descent at 2 m and 40 m. Matching the solar trajectory in both clouds-off controls isolates the cloud work. Each descent has its own budget verdict and cadence trigger, so cheaper held frames cannot hide lighting refreshes.
  2. WP27.1 replays the fair 10° views toward, across and away from the Sun on Metal and Chrome, including the procedural and placed overlap. A stripe repair that changes density or its reconstruction also carries the affected WP17.7 player-view and Sun-path comparisons onto the candidate digest.
  3. WP27 now declares `"alone": true`, the same quiet-machine reservation used by WP17 and WP25.
## WP26 Local density volume trial

- 2026-11-30. Checkpoint `3fab013c8` uses the connected profiles at the near weather keys and in
  distant local volumes. The view and Sun path skip empty intervals. WorldLight uses the cached
  light-space path with local refinement at grazing Sun. The unmarked 2 m and 40 m pans and held
  sunset all have verified elapsed playback on Metal and Chrome. Metal ran at the 67% gameplay
  floor with TAAU. [Candidate, digest and receipts](../../../.orchestrate/evidence/CLOUDS/WP26/README.md)
- The builder would hold the whole look at the shipped-game bar. Distant heaps still read as
  detached forms and the held sunset shows bands in lower clouds. The owner judges this checkpoint
  for WP26.2 before WP17's capture-off cost and cadence qualification.

## WP26 Regional bank replacement

- 2026-11-30. Checkpoint `628b0d2d3` uses regional growth to group wider, uneven
  crowns and leave clearings. A lobe-scale Sun integral carries the local shaded
  core and joins the direct path to the existing light-space cache. The same
  form digest appears in all six matched Metal and Chrome player clips, with
  Metal at the 67% floor and TAAU active. The 36 retained frames match their
  submitted RGBA hashes and the movies retain elapsed submission times.
  [Replacement clips and verification](../../../.orchestrate/evidence/CLOUDS/WP26/replacement/README.md)
- The builder would advance this sky for owner judgment. The independent visual
  opinion would hold for remaining flat interior light and a sunset shelf. The
  first reply, “2 - replan”, is recorded against the earlier look.
  [WP26.2 feedback](RECORD.json) ·
  [Independent visual opinion](../../../.orchestrate/evidence/CLOUDS/WP26/replacement/independent-visual-review.md)

- 2026-11-30. WP26.2 passes on the four fair pans at `628b0d2d3`. The closeout
  verifier matched the Metal and portable Chrome WebGPU captures at both eye
  heights to the recorded checkpoint and form digest. WP17 owns the gameplay
  cost and cadence qualification. WP27 uses the two held sunset clips as its
  baseline. [Acceptance and verification](../../../.orchestrate/evidence/CLOUDS/WP26/fair-weather-acceptance.md) ·
  [WP26.2 owner feedback](RECORD.json)
- The workspace check exposed a missing weather-key prelude in the Sun-path
  shader layout test. The test now uses the runtime prelude generator to
  validate both weather-key modes for the plain, placed and ground-reference
  shaders.
- 2026-12-01. The plume weather map now uses the CPU field's occupied segments
  and upper-sum optical depth. Initial game setup and cooked attachment
  construct the selected Shade through the same path. The refresh-age overlay
  decodes sparse sky ages and displays current surface stops at age zero.
  [Review fixes and target evidence](../../../.orchestrate/evidence/CLOUDS/WP26/review-fixes/README.md)
- 2026-12-01. Local-volume view and overlay traversal now retain spans that
  intersect the placed-cloud footprint. The Sun path integrates placed
  extinction across every height slice, including skipped procedural bins.
  The three directed gallery clouds and their three ground shadows are visible
  again on Metal and portable Chrome WebGPU. A Metal readback matches the
  placed body against the CPU field and clears both products when the body is
  removed. [Gallery captures and readback](../../../.orchestrate/evidence/CLOUDS/WP26/gallery-repair/README.md)
- 2026-12-01. Local volumes retain the authored weather windows for the
  full-share library sky. At the gallery camera the placed-block table covers
  1,156 blocks with the authored window, within its 4,096-block limit.
  Metal and portable Chrome WebGPU both submit the 2 m noon view at tick 300
  with 16 library volumes and zero procedural share. The near body, horizon
  clouds and valley shadows are visible alongside the WorldLight controls.
  [Full-share gallery proof](../../../.orchestrate/evidence/CLOUDS/WP26/full-share/README.md)
- 2026-12-01. The merged WP26 renderer missed both WP17.7 GPU limits at both heights. WP28 isolates the costs and repairs weather and Sun updates. WP29 repairs view rendering against the four owner-accepted pans. WP17 qualifies the new digest in the comparison window and at full screen, then WP27 takes the sunset before WP25's wind series. [Measured handoff](../../../.orchestrate/evidence/CLOUDS/WP17-handoff.md) · [Repair design](DESIGN.md#fair-weather-renderer-repair-wp28-and-wp29)

## CLOUDS design review at `78f681a78339`

1. WP27.2 measures the held sunset and the +3° to −6° descent at both heights at the actual full-screen extent. Each case must pass both GPU limits and the presented-time check. Each fair height keeps its WP17 receipts only with evidence that the final digest preserves its work and settings. Otherwise WP27 repeats its GPU and cadence brackets. [Sunset qualification](DESIGN.md#sunset-inspection-wp27)
2. WP28 and WP29 each declare `"alone": true`. The cost attribution and update budget in WP28 and the 2 m handoff bracket in WP29 now have scheduled quiet windows. [Repair design](DESIGN.md#fair-weather-renderer-repair-wp28-and-wp29)
3. WP17.7 matches replay inputs, scale and effects to the four accepted WP26 pans. Its timed Metal arm must use the sampling policy seen in the repaired player view at that extent, including any 4×4 stable interiors. WP17.5 retains its five benchmark overrides. [Qualification items](DONE.json)

Took the frame-rate suggestion. Each full-screen receipt records the game’s 120 Hz request alongside the panel rate, so a launch capped at 60 Hz can be identified before judging missed refreshes. [Full-screen protocol](DESIGN.md#gameplay-cost-wp177)

- 2026-12-01. The lead paused WP28 after its quiet reservation covered building from 13:13 to 15:05.
  Resume at `build/clouds-wp26@8a6da097c` with its [Metal attribution and update receipts](../../../.orchestrate/evidence/CLOUDS/WP28/README.md).
  WP30–31 time the fair repair, WP33–35 time the prebuilt sunset trial and WP36 records wind after acceptance. Build, fix, inspection and owner turns use the ordinary schedule.

- 2026-12-01. Design review at `8dc29ae53df6`, finding 1. WP30–31 and WP33–35 close on the GPU budgets and the raw traces and marked game logs for required cadence brackets. WP17.7 and WP27.2 export the traces, check interval coverage and decide cadence before qualification. WP36 closes when all eleven wind arms are recorded. WP25 checks their coverage. [Timing windows](DESIGN.md#fair-weather-renderer-repair-wp28-and-wp29)
- 2026-12-01. Finding 2. WP25.1 now requires the reviewer to match the accepted release and recompute all five wind comparisons from WP36’s retained OS times. WP19.4’s scripted cases retain automated coverage of the scorer in a clean checkout. [Wind protocol](DESIGN.md#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20)
- 2026-12-01. Design review at `7b7609eb3c2e`, Must Fix 1. WP30–31, WP33–35 and WP36 now check the same handoff for each timing-off arm. The scoped recorder identifies the owned kernel recording while live and retains it alongside that arm’s trace bundle, launch record and marked game records for offline review. WP17.7, WP27.2 and WP25.1 can recover presented times from those inputs to check coverage and score cadence. [Timing-off recording handoff](DESIGN.md#fair-weather-renderer-repair-wp28-and-wp29)
## WP28 Weather and Sun-path update repair

- 2026-12-01. The 2 m Metal controls yielded little change from fixed compose outputs or the local
  bank-lighting bypass. The noon readback saw cached lighting, with no local bank marches. Removing
  the compose draw reduced its interval but left a substantial residual with the attachments still
  bound. This directs WP29 toward traversal and scene-pass integration. [Attribution and replay](../../../.orchestrate/evidence/CLOUDS/WP28/README.md#wp281--matched-attribution)
- The native local-volume map skips the unused heaped chord work. Sun paths retain verified clear
  columns and batch high-Sun rows within the existing age bounds. The grazing integration is retained.
  In the seed-39 fair valley the combined updates averaged 0.699 and 0.723 ms on two warmed
  AppleTile release runs, against 3.380 ms landed. The Metal controls covered the column recipe and
  checked a moved window and a placed caster cleared on the existing renderer. [Timing, images and controls](../../../.orchestrate/evidence/CLOUDS/WP28/README.md#wp282--weather-and-shade)
- The five historical V1 graph comparisons passed on Metal after projecting out the clear-column
  buffer owned by each live Sun-path pass. The original snapshots still check pass order, attachment
  storage and transient lifetimes. [Metal graph comparisons](../../../.orchestrate/evidence/CLOUDS/WP28/resume-graph-metal-final.log)


### WP28 review fixes

- 2026-12-02. Queue uploads now track the weather map’s axes independently of the submitted window.
  The discarded recenter test matches three complete Metal textures with zero differences. The scheduled
  seed-39 strip retains 97 of 128 columns and stores all 31 changed payloads. Sky cost rows inventory
  all three Sun clear-column buffers once and reject duplicates without rewriting pre-cache records.
- In the refreshed 2 m Metal bracket the six updates averaged 0.781 and 0.773 ms versus 3.799 ms
  landed. The deterministic trace controls match ray and density work, weather keys, phase, opacity
  and exits. Noon local bank lighting does no work. The compose attachment residual remains for WP29.
  [Review-fix receipts](../../../.orchestrate/evidence/CLOUDS/WP28/fix-round/README.md)

## Forest valley cloudscape repair

- 2026-12-05 Owner reported lumpy, gridded clouds and vertical bobbing in play. Matched the supplied crop to the away-facing seed-39 valley bank on Metal and Chrome. The field’s life transform moves all internal features together. Direct-source opacity isolates the large holes before lighting. Dense refresh and extra local light alone retain the soft, grey body. [Diagnosis, motion and controls](../../../.orchestrate/evidence/CLOUDS/diagnosis-2026-12-05/README.md)
- 2026-12-05 WP37.1–3 added. The first playable repair anchors growth at the condensation base and restores a connected, legible bank on the reported sightline. Separate Mac and Chrome holds, wind and lapse inspections expose both model motion and history errors. The source regression covers query, shade and camera independence.
- 2026-12-05 WP38.1–3 added. Extend the field and footprint-filtered detail to the whole sky, then select sparse reconstruction against moving gameplay and a dense control. The prior pans allowed perforated banks and noisy margins to pass. WP39.1–3 added for directional light through the same material at noon, low Sun and sunset, including the land.
- 2026-12-05 Recast paused WP29 after the three playable milestones. WP29.1 screens the integrated release and keeps the existing gameplay budgets, quiet-bracket handoff and accounting. WP29.2 judges the moving repaired sky on both targets against the written whole-look list. WP26’s particular pans and the unqualified packed trial remain historical evidence.
- 2026-12-05 WP17.7 and WP17.2 now judge the qualified digest in ordinary play at the established replay inputs. WP32.1 and the WP32/WP27 quality bars carry the same daylight and sunset inspections. The prior wording made resemblance to the old images a condition of acceptance. WP27.3 retains the owner’s sunset decision. The new field fits the existing C4 contracts and the SHOWCASE dependency on WP27.

- 2026-12-05 Moved the module’s standing scope assumptions and inspection conditions out of the active plan. The owner’s 14 November permission covers Broadsides-authored work, including the cloud library. Third-party licences still apply and GPL or share-alike material stays excluded. The earlier broad library lobes showed weak noon relief. WP12 records that limitation and the lead retains the separate follow-up. [Reuse terms](DESIGN.md#proof-and-builder-handoff) · [Noon-relief follow-up](DESIGN.md#the-noon-relief-follow-up)

- 2026-12-05 Design review, Must Fix 1. WP29.2 now retains the optimized Metal and Chrome sequences across the ridge turn and opposite-bearing cut so the first displayed frame can reveal stale history. WP32.1 judges daylight form and ridge edges in the noon pans. It credits qualified lifecycle and camera-motion takes per target when their paths and settings match and replays the affected WP37 or WP38 segment otherwise.
- 2026-12-05 Took the wind-replay suggestion in WP37.1–2. Restarting at a recorded mature tick lets the reviewer follow the same visible shoulder past the ridge before the generation dissipates.
- 2026-12-05 The lead judged the anchored-front Metal noon sky plausible at player size after the repeat-attempt stop. WP37.1–2 now judge overlapping billows, patch and strip artifacts, and anchored motion on both targets. The selected runtime is `85e9219e1`, with documentation at `7e08bcc80`. WP37.3 and the recorded takes carry forward. The archived wind replays start from the tagged shoulder at Metal tick 799 and Chrome tick 798. [Handoff](../../../.orchestrate/evidence/CLOUDS/WP37-handoff.md) · [Playable and evidence](../../../.orchestrate/evidence/CLOUDS/WP37/anchored-front/README.md)
- 2026-12-05 WP40 takes the remaining blunt face, level lower outline and merged sunlit lobes after WP39, before gameplay cost qualification. It tests a depth-separated pair of updrafts and a lower recess against the same noon view on Metal and Chrome, with at most one structural revision.
- 2026-12-05 Design review, Must Fix 1. The WP40 design and WP40.3 keep each origin inside its generating site and the full profile within the existing search reach. Density can cross the site edge, as it does on the checkpoint’s foreground shoulder. [WP37 ray measurements](../../../.orchestrate/evidence/CLOUDS/WP37/anchored-front/ray-paths.txt)
- 2026-12-05 Design review, Must Fix 2. WP29’s design and WP29.2 now use the optimized release’s existing 40 m noon pan on Metal and portable Chrome to judge whether the recessed lower right shoulder still breaks the outline and separates the sunlit lobes.
- 2026-12-05 WP37 builder closeout. Carried the selected anchored-front runtime forward unchanged and relaunched its checksummed Metal and Chrome builds. Both passed the revised noon inspection. The archived 1× holds, zero-wind lapses, mature-bank wind replays and frozen refresh controls verified anchored growth and sideways drift. The tagged CPU and Metal witnesses verified shared view, Sun and query keys. No frame-budget or physical-display cadence claim. [Playable, launch recipes, unmarked takes and builder proofs](../../../.orchestrate/evidence/CLOUDS/WP37/closeout/README.md)
- 2026-12-05 WP37 review repair. View and Sun path now pack the plume's own fine-noise stretch at
  their respective air-frame origins. Headless plume density uses the renderer's edge response
  with one set of model-sourced coefficients. The Metal point witness observed zero origin delta
  at equal footprints for both heaped recipes. Its core and surviving fringe matched the headless
  response at equal inputs. The labelled anchored-life samples were unchanged.
  [Material and keyed evidence](../../../.orchestrate/evidence/CLOUDS/WP37/review-fix/WP37.3.md)
- 2026-12-06 Moved WP40 ahead of WP38. The blunt right shoulder persisted in WP38’s held dense controls on both targets. WP38 resumes from `build/clouds-afff34b4` at `17cdbf82ca64` with the qualified repair for its whole-sky inspection. [WP38 handoff](../../../.orchestrate/evidence/CLOUDS/WP38-handoff.md)
- 2026-12-06 WP40 builder evidence. Replaced the fourth baked profile's wide low slab with depth-staggered updrafts and a higher interior join. Both unmarked noon views show the base stepping up behind the near lobe, with distinct lit crowns on one shaded body. Same-key optical pairs and lifecycle takes locate the recess in the volume. The tagged cross-site support, committed view and Sun witnesses, dense Metal trace, frozen holds and wind replays passed. The fit, keyed reconstruction and sampling budget are unchanged; gameplay cost was not measured. [Target evidence, exact playable and replay](../../../.orchestrate/evidence/CLOUDS/WP40/README.md)
- 2026-12-06 Split WP39’s noon directional light and thin-edge work into WP41 before WP38. The retained `29a66d4675a9` runtime rejected old history at the cuts on both targets, but its opposite bank still read as a slab. WP41 qualifies two fair noon holds on the retained field. WP38 then replays its full inspection on the combined build. WP39 carries the selected lighting through sunset with the valley in view. [WP38 handoff](../../../.orchestrate/evidence/CLOUDS/WP38-handoff.md)
- 2026-12-06 Design review, Must Fix 1. WP41’s single revision can taper the attached fringe in the shared profile if dense-current extinction shows the opposite overhang stays opaque to its tip. WP41.1–2 judge sky showing through the tongue on Metal and portable Chrome. The trial preserves the seeded corridor and shoulders, and WP38 takes the qualified field and lighting together. [Reviewed extinction and light](../../../.orchestrate/evidence/CLOUDS/WP38/connected-fringe/cut-light/dimmer-and-mass-1x.png)
- 2026-12-06 WP41 starting point. The retained WP38 source at `29a66d4675a9` matches the `55f5a2712` playable and includes WP40’s reviewed shoulder. The WP38 handoff records the earlier two-device measurements for WP38.3. [Playable and recipes](../../../.orchestrate/evidence/CLOUDS/WP38/noon-relief/playable/README.md) · [WP38 handoff](../../../.orchestrate/evidence/CLOUDS/WP38-handoff.md)
- 2026-12-06 Design review, Must Fix 1. Moved WP42 before WP41 so dusk work can start from the retained candidate at `36828e7ec`. WP42.1–2 judge the combined playable on the frozen ENVIRONMENT route at `79aba7dc5903`. Both WP41 noon items remain open for WP38. Took the renderer-path suggestion so the builder can distinguish the forest deck and puff material under per-pixel lighting from WP41’s sparse plume daylight response. [WP41 trial handoff](../../../.orchestrate/evidence/CLOUDS/WP41-handoff.md)
- 2026-12-06 WP42 now waits for ENVIRONMENT WP3 to supply a repaired near-medium checkpoint. Both dusk inspections resume from the retained renderer at `50b1c7332` on that checkpoint. [WP42 builder handoff](../../../.orchestrate/evidence/CLOUDS/WP42-handoff.md)

## WP42 Forest hollow at dusk

- 2026-12-06. Landed the protected leading join and receding lee-side folds from `27216d22f118`, shared by the view and Sun paths. The bounded grazing-Sun refinement and directional twilight fill keep a transmitting fringe around the darker volume without changing ENVIRONMENT's authored inputs.
- WP42.1 and WP42.2 passed fresh T2 realtime inspections on native Metal and hardware Chrome WebGPU, with the five fixed witnesses verified on both targets. The cloud bank retains separate masses into blue hour without stacked ledges or repeated grooves. This is the cloud-only result on the exact frozen ENVIRONMENT WP3 playable `3118ae27e5dd`. Terrain steps, mist contact and the overall scene remain ENVIRONMENT WP1's judgement. [Target takes, receipts and playable](../../../.orchestrate/evidence/CLOUDS/WP42/QUALIFICATION.md)
- The integrated Metal contract caught false reactivity in steady opaque Ground Clear clouds. Scope filtered sky metadata to the ground plume composition path. The default puff path still uses the resolver's exact-stop metadata, and the qualified forest plume path still uses the same filtered front, coverage and reactive value.
- 2026-12-07 WP42 review fixes. Landed the complete seven-profile plume field (`plume.rs`, `bake_plumes.py`, 251,559-byte `plume-profiles.bin`) and `weather_filtered_firm` footprint damping with brick occupancy masks (`far.rs`, `threshold.wgsl`, `material.wgsl`, `read.wgsl`, `density.wgsl`) on this branch so `HEAD` carries zero unmerged cloud dependencies. Replaced square box borders and thin trailing bars in `bake_plumes.py` with radial horizontal bounds, a soft cumulus base floor, tighter crown buds, and rounded tongue/leeward profiles, and clamped distant far-profile sampling to mip 2 in `read.wgsl`, removing the upper-bank inverted-V diamond wedges, straight planar right cut, and blocky sunset-horizon silhouettes. Fixed the inverted `afterglow` smoothstep in `trace.wgsl` / `trace_library.wgsl` so warm twilight horizon fill decays smoothly by `-5°` while upper-sky blue-hour fill remains active. Verified all 69 `thrum-cloud-model` tests, 29 `thrum-clouds` Metal GPU tests (`--lib`, `trace_depth_gpu`, `weather_range_gpu`), and fresh unmarked 1280×720 T2 realtime dusk takes plus all five fixed-tick witnesses (`225, 238, 246, 275, 282`) on Mac Metal and hardware Chrome WebGPU built directly from `HEAD` plus only the non-cloud frozen ENVIRONMENT route overlay (`5f0ccd98...`). Updated `docs/design/maturity.json` `dusk_bank_evidence` to match `HEAD`. [Qualification record, exact digests and takes](../../../.orchestrate/evidence/CLOUDS/WP42/QUALIFICATION.md)
- 2026-12-07 WP42 GPU test shader fix. Updated the three GPU test probe shaders (`between_centres_gpu.rs`, `heaped_erosion_gpu.rs`, `weather_volume_gpu.rs`) to pass `vec2<f32>` thresholds to `procedural_density` and `weather_heaped`. Verified all 62 `thrum-clouds` tests (`cargo nextest run --locked -p thrum-clouds --profile gpu-tests`), all 69 `thrum-cloud-model` tests, `cargo fmt --check`, `cargo clippy -D warnings`, and `scripts/repo_check.py`. No runtime shader or visual behavior changed; the existing Metal and Chrome dusk captures remain valid.

## WP41 Noon light on the retained banks

- 2026-12-07. Built on `main` (which already carries WP42's seven-profile plume field and `weather_filtered_firm` damping). Enabled `cloud_daylight_source` across all view-to-Sun bearings at high Sun on sparse heaped clouds (keeping `placed.x == 0`, low `deck_fraction`, and low-Sun dusk paths unchanged). Replaced the coarse noon light march with a six-step local Sun-ray integral (`24 + 0.56 * marched` m) joined to `cloud_sun_depths` at its endpoint, paired with two rising flank sky-access paths (`72 m` near tap + filtered outer tap), view-dependent `cloud_solar_beam` with thin-fringe forward-peak attenuation, and sky-access-modulated multiple scattering and ambient fill.
- In `bake_plumes.py`, updated profile 6 (`rising_bank_voxel`) to use the rolled cumulus base, carved an underside recess between its front and rear shoulders, and extended a physically thin (`ry = 0.046`) continuous wispy tongue sheet across the fair-weather erosion band so background sky shows through the outer tongue before its tip while the shaded root stays attached.
- Verified: all 69 `thrum-cloud-model` tests, all `thrum-clouds` GPU tests (`--profile gpu-tests`), and fresh unmarked 1920×1080 T2 fixed holds (`owner` and `opposite`, seed-39 fair 40 m noon) on both Mac Metal (`apple-tile`, 67%, TAAU) and portable Chrome WebGPU (100%, TAAU). [Noon holds, receipts and playable builds](../../../.orchestrate/evidence/CLOUDS/WP41/README.md)
- 2026-12-08 WP41 review fixes. Addressed both Must Fix findings on the translated opposite view (`WP41.1` and `WP41.2`): (1) Removed the smooth ellipsoidal carve (`recess_d`) and detached lower sheet from profile 6 (`rising_bank_voxel`) in `bake_plumes.py`, raised its upper lobes to `radius[1] >= 0.28` so `plume_buds` sculpts multi-scale cauliflower shoulders and pockets instead of smooth laminar diagonal fins, and monotonically tapered the attached outer tongue across the fair-weather erosion band so CPU `probe_grid` transmittance rises continuously through `T = 0.32..0.67` before the tip with zero detached specks (`T >= 0.95` for `y >= 369`). (2) Switched profile 5 (`BANKS[5]`) to `rolled_bank` and reshaped its upper crown into a naturally tapering rounded cumulus dome, removing the pinched anvil/horn cap on the opposite right-hand bank. Verified all 69 `thrum-cloud-model` tests, CPU `probe_grid` transmittance, and fresh unmarked 1920×1080 T2 fixed holds on Mac Metal and portable Chrome WebGPU. [Updated noon holds and transmittance grid](../../../.orchestrate/evidence/CLOUDS/WP41/README.md)
- 2026-12-08 WP41 review round 2 fixes. Addressed both repeat Must Fix findings on `site (0, -2)` (profile 6, which sits under a 5.5:1 world horizontal-to-vertical aspect stretch at `half_width = [4872, 2955] m`, `height = 1774 m`): (1) Rebuilt `BANKS[6]` with narrow local-`x` radii (`rx = 0.13..0.19`) and tall upright crowns separated by genuine vertical saddles on the camera-facing `-z` flank, and replaced `rolled_bank`'s isotropic warp in `rising_bank_voxel` with world-aspect-compensated 3D warp frequencies (`8.5 * x`, `3.6 * y`, `5.8 * z`) and displacements (`0.08`, `0.11..0.25`, `0.11`), eliminating the straight ~32° pancake-sheared diagonal ramp and laminar folds. (2) Applied a full-height monotonic taper (`below = smooth((0.68 - y) / 0.14)`) onto a gentle transmitting plateau (`scale = (1.0 - 0.77 * taper) * (1.0 - 0.55 * taper * tip)`) across the attached outer tongue so 4×3 px site-isolated CPU `T_near` transitions smoothly through `0.20..0.82` across `x = 480..520, y = 321..357` (rendered Metal `B - R = +18 -> +28 -> +35 -> +57 -> +84` at `y = 342`) with zero detached puffs (`T_near >= 0.97` for `x >= 524`). Verified all 69 `thrum-cloud-model` tests and fresh unmarked 1920×1080 T2 fixed holds on Mac Metal and portable Chrome WebGPU. [Updated noon holds and site-isolated transmittance](../../../.orchestrate/evidence/CLOUDS/WP41/README.md)
- 2026-12-08 WP41 review round 3 fixes (landed at `737c218a20e2`). Fixed both root causes behind `site (0, -2)` (profile 6) reading as a smooth backlit wedge with an opaque white-tipped tongue: (1) In `trace_library.wgsl` (`cloud_daylight_source`), soft-compressed Mie forward scatter (`beam / (1.0 + 11.0 * beam)`) and damped shallow direct scatter on thin fringes (`1.0 - 0.82 * exp(-0.9 * sun_depth) * fringe`) to prevent rim clipping and bright white tip warts, and split `cloud_sky_depth` into `(near_density, near_tau, far_tau)` at billow scale (`115 m`) with a rising anti-solar sky probe (`normalize(vec3(-direction.x, 1.05, -direction.z))`) and local billow-shoulder relief so shaded leeward undersides carve 3D cauliflower depth. (2) In `bake_plumes.py`, rebuilt `BANKS[6]` with staggered cumulus domes (`rx >= 0.20`, `ry >= 0.28`), Nyquist-safe warp (`4.0, 9.4, 16.0`), a softer outer-shell ramp (`depth / 0.60`) so runtime `128³` `shape_noise` erodes cauliflower detail across the close bank, and a continuous attached outer tongue taper (`T_near = 0.03..0.09` at root `x = 360`, `0.23..0.87` across `x = 368..404, y = 294..324`, `>= 0.96` beyond `x = 408`). Verified all 69 `thrum-cloud-model` tests, all 17 `thrum-clouds` library tests, and fresh unmarked 1920×1080 T2 fixed holds (`owner` and `opposite`) on Mac Metal and portable Chrome WebGPU built directly from `737c218a20e2`. [Merged-commit noon holds and transmittance probe](../../../.orchestrate/evidence/CLOUDS/WP41/README.md)
- 2026-12-08 WP41 review round 4 fixes (landed at `360e94d8cd37`). Fixed the three remaining regressions on `site (0, -2)` (profile 6) while keeping owner noon view, `site (2, -2)` (profile 5), and the opposite translucent tongue passing: (1) In `bake_plumes.py` (`rising_bank_voxel`), restored the steep `/ 0.35` body depth ramp (matching `rolled_bank_voxel`) so the outer shell sits in `128³` `shape_noise`'s crisp cauliflower erosion band, keeping the gentle thinning ramp (`0.35 + 0.25 * taper`) strictly on the `-x` tongue (`x < -0.18`). (2) In `BANKS[6]`, bridged the mid-level gap between the `+x` and `-x` stacks (`rx >= 0.20, ry >= 0.28` across upper domes so `plume_buds` stays active, eliminating the `yaw = 20°` two-blob bar) and stepped the `-x` shoulder down into the tongue root (eliminating the ~114 px vertical right wall at `yaw = 45°`). (3) In `trace_library.wgsl` (`cloud_daylight_source`), replaced post-exponential `beam / (1 + 11 * beam)` clamping with a pre-exponential Mie forward-scatter phase cap (`phase_cap = (0.042, 0.040)`), tightened `cloud_sky_depth` to `front = 72 m` with an outward leeward probe (`y = 0.35`) and lateral `min(left.x, right.x)` relief, preserving `sun_depth = 0..4` billow shading gradients and `thin_damp` on the tongue while cutting clipped pixels ~5× (`3.06%` Metal / `3.45%` Chrome) and bringing `UL-crown` 2px Laplacian RMS to `1.58` (vs `1.45` on `site (2, -2)`) on Metal and `1.97` (vs `2.02`) on Chrome. Verified on `360e94d8cd37`: 69/69 `thrum-cloud-model` tests, 17/17 `thrum-clouds --lib` tests, site-isolated CPU transmittance probe (`T_near = 0.00..0.03` at root `x = 300..360`, `0.13..0.89` across `x = 364..404, y = 294..326`, `>= 0.95` beyond `x = 408`), and fresh unmarked 1920×1080 T2 fixed holds (`owner` and `opposite`) on Mac Metal and portable Chrome WebGPU. [Merged-commit noon holds and transmittance probe](../../../.orchestrate/evidence/CLOUDS/WP41/README.md)

- 2026-12-08 WP38 builder evidence. Integrated WP41's qualified field, lighting and reconstruction (`form_digest = c26578ce5b27957e2b8532cd909fe089e359d9605c4bfa192a0aac91cb46da6d`) with `ridge_turn` capture motion, `clouds-inspect` pass-timing support, Chrome `refresh_stride` / `cloud_resource_bytes` / 0-based `submission_id` receipts, and the `set_haze_eye` cut-invalidation fix (`examples/v1-game/src/host.rs`, `examples/v1-game/src/host/web.rs`) so yaw-only cuts immediately reject temporal history on the first submitted frame. Verified on Mac Metal (`apple-tile`, 67% TAAU) and portable Chrome WebGPU (100% TAAU, zero overload events and zero timestamp clamps across all 9 takes): 2 m and 40 m fair and broken pans, 40 m translating ridge turn / opposite-bearing cut / return cut (8/8 cuts rejected history on the exact first submitted frame; Metal at stride 1), and held broken 40 m dense-current (`stride 1`) vs production (`stride 2`) matched-phase comparison (`0.242/255` sky-half mean max-ch on Metal, `0.204/255` on Chrome; residency `229,386,812` bytes on both targets; named GPU pass medians recorded including WP41 noon light). Verified 69/69 `thrum-cloud-model` tests, `occupied_profile_bricks_include_interpolation_at_both_sides_of_a_face`, and `anchored_bank_reaches_the_submitted_view_and_sun_on_the_same_key` (`view T = 0.013626`, `Sun tau = 5.105469`). [Two-target inspection and playables](../../../.orchestrate/evidence/CLOUDS/WP38/final/README.md) · [Field, dense-vs-production, and GPU witness](../../../.orchestrate/evidence/CLOUDS/WP38/final/WP38.3.md)

- 2026-12-09 WP38 review round 1 fixes (commit `4f60cfd1e`, `form_digest = 2629ea45ae67ff3af3eda6fc96c872ab07a49c8d711a5c5104432468264761a4`). Addressed all three Must Fix findings from `.orchestrate/evidence/CLOUDS/WP38-review.md`: (1) Forced `trace_stride = 1` and `history_valid = false` across live `coverage_and_kind` changes even on `Stops::SparseSky` (`crates/thrum-clouds/src/layer.rs`), added opacity/depth neighbourhood clamping on low-motion off-lattice texels and steady `cloud_ray_phase` accumulation (`mix(value, retained, 0.5)`) in `resolve_sparse_sky` (`crates/thrum-clouds/src/layer/resolve.wgsl`), eliminating the 2×2 stale-history checkerboard halo during live `fair -> overcast` preset ramps on both Mac Metal (`stride 1 = 20` ramp frames) and Chrome WebGPU (`stride 1 = 11` ramp frames). (2) Tightened `fine_weight = 1.0 - smoothstep(3.0, 8.5, footprint / fine_texel)` (`crates/thrum-clouds/src/weather_volume/threshold.wgsl`), eliminating regular vertical stipple and detached specks on ~12–16 km frayed wings at `yaw ≈ −135°` on Chrome's `960×540` layer while keeping near banks crisp. (3) Added live per-submission `cloud_upload_bytes` and `cloud_trace_stride` accounting across `SkyProducts`, native capture, and Chrome WebGPU capture; removed dead `THRUM_CLOUD_TRACE_WORK=1` from `playable/inspect.sh`; ran the current-`HEAD` Metal GPU probe across near, overlap, far, opening, 4 recentering shifts, `fair`/`broken(0.78)`/`zero_cov`, and verified all 19 fresh unmarked 1920×1080 T2 `realtime` takes (10 Metal, 9 Chrome WebGPU, zero Chrome overloads/clamps), 69/69 `thrum-cloud-model` tests, 5/5 `thrum-clouds::layer` tests, and keyed Metal GPU tests. [Two-target inspection and playables](../../../.orchestrate/evidence/CLOUDS/WP38/final/README.md) · [Field, dense-vs-production, and GPU witness](../../../.orchestrate/evidence/CLOUDS/WP38/final/WP38.3.md)

- 2026-12-09 WP38.2 review round 2 fix (commit `792a8e2e3`, `form_digest = ad41433e781daa5a65aac3592da4dff437bd825b6558ce1272941702e1f955f1`). Fixed the repeat Must Fix on Chrome WebGPU (`WP38.2`): computed each ray's real per-pixel angular footprint `pixel_angle = max(length(ray_y - ray), 1.0 / f32(size.y))` in `crates/thrum-clouds/src/layer/trace.wgsl`, faded `PLUME_FINE_STRETCH` (`fine_texel = 6.506 m`) before Nyquist aliasing via `fine_weight = 1.0 - smoothstep(1.5, 3.2, footprint / fine_texel)` in `crates/thrum-clouds/src/weather_volume/threshold.wgsl`, and dropped the no-op `traced` blend in `crates/thrum-clouds/src/layer/resolve.wgsl`. Verified 11/11 CPU/WGSL `thrum-clouds` tests, 3/3 Metal GPU tests (`cloud_history_keeps_uniform_radiance_across_storage_changes`, `heaped_material_is_invariant_to_sampling_origin_on_metal`, `anchored_bank_reaches_the_submitted_view_and_sun_on_the_same_key`), native + `wasm32-unknown-unknown` Clippy clean, and 7 fresh unmarked 1920×1080 T2 `realtime` Chrome WebGPU takes (`overload_events = 0`, `timestamp_clamps = 0`) with 1:1 `yaw ≈ −135°` crops in `fair` and `broken` at `2 m` and `40 m` matching the Mac Metal reference crops with zero vertical stipple or detached specks. [Two-target inspection and playables](../../../.orchestrate/evidence/CLOUDS/WP38/final/README.md)

- 2026-12-09 WP39 builder evidence (`form_digest = bd41ef3e81e889b005df4769152aa4dd13c5dad7bbab8b1387efc4632d4ed879`). Carried WP41's noon lighting and WP42's low-Sun/twilight sculpting across the sparse valley daylight path (`crates/thrum-clouds/src/layer/trace_library.wgsl`, `crates/thrum-clouds/src/layer/trace.wgsl`): added `cloud_valley_low_sun` (5-tap billow-resolving Sun march handing off at its exact endpoint to the shared Sun-path product with grazing key-plane filtering) and `cloud_valley_low_ambient` (3-direction volumetric sky-access and near-billow slope probe with directional `environment_sky_radiance` horizon and upper-sky fill down into civil twilight), plus `sun_lighting_changed` in `crates/thrum-clouds/src/layer.rs` to force `trace_stride = 1` and `history_valid = false` during rapid low-Sun descent so un-reconstructed Chrome WebGPU shows zero 2×2 stale-lighting checkerboard while held-Sun views stay at `stride = 2`. Verified 12 unmarked `1920×1080` T2 `realtime` takes across Mac Metal (6 takes: fair/broken noon, 10° hold/turn, and sunset-to-twilight descent) and Portable Chrome WebGPU (6 takes: all `overload_events = 0`, `timestamp_clamps = 0`, residency `229,386,812` bytes), 1:1 original-size crops on both targets, `lighting_stage_snapshots` Metal GPU readback (10° exposed shoulder vs sheltered recess: `1.593×` pre-air, `1.601×` post-air, `1.601×` final display linear), shadow-only receiver / view-ground handover GPU tests (`shadow_only_gpu`, `transport_gpu`, `ground_band_gpu`, `medium_coefficients_gpu`, `ground_band_receivers_gpu`, `view_volume_handover_gpu`), 17/17 `thrum-clouds --lib`, 60/60 `thrum-cloud-model`, native clippy, and `./dev check-web`. [Two-target inspection and playables](../../../.orchestrate/evidence/CLOUDS/WP39/README.md) · [Shared optical path and costs](../../../.orchestrate/evidence/CLOUDS/WP39/WP39.3.md)

- 2026-12-09 WP39 review round 2 fix (`form_digest = f86872c3dbe1085858ff06bbeab10bddd6eb78452a83dcd8e93d7672ffd6d5d9`). Addressed all three Must Fix findings from `.orchestrate/evidence/CLOUDS/WP39-review.md`: (1) Replaced `cloud_valley_low_ambient` + 2-stream `cloud_source_with_diffuse` on `valley_plume` with unified multi-scale `cloud_valley_low_source` (`crates/thrum-clouds/src/layer/trace_library.wgsl`, `crates/thrum-clouds/src/layer/trace.wgsl`), extended `cloud_valley_low_sun` to a 6-tap exponential Sun march reaching `mix(900.0, 3200.0, twilight)` m before exact endpoint handoff to `cloud_sun_depths`, tightened solar rim to `sun_rim = smoothstep(0.992, 0.9992, sun_alignment)` (`~2.3°–7.2°`), and widened `low_sun_env = 1.0 - smoothstep(0.36, 0.62, atmosphere.sun_lux.y)` so noon skips low-Sun probes completely — eliminating the 360° uniform rim halo and two-tone cel-shaded bands at 10° and sunset. (2) Kept `relief_weight` active to `transmission = 0.004`, replaced the unattenuated ambient floor with two-stream transmittance `1 / (1 + 0.75 * (1 - g) * depth)`, capped twilight `ray_sky`, switched `crates/thrum-render/src/atmosphere/products_aerial_far.wgsl` far-horizon blend to scalar luminance-weighted `far_w`, and matched `crates/thrum-render/src/atmosphere/overlay_aerial_terminal.wgsl` to `sky_draw.wgsl` — restoring deep 3D twilight body volume and eliminating glowing cyan-cream distant horizon cutouts and dark outlines. (3) Added the production `valley_plume` path to `crates/thrum-clouds/src/layer/diagnostic.wgsl` + `valley_plume_stage_comparison` Metal GPU test (`crates/thrum-clouds/src/shade/tests.rs`: 10° exposed/sheltered `2.39×` pre-air / `2.08×` post-air & display; 1° sunset `1.98×` pre-air / `1.83×` post-air & display at identical `3131.9 m` altitude), enabled WebGPU pass timings across all `*-web.json` recipes, and regenerated all 14 matched unmarked `1920×1080` T2 `realtime` takes (7 Mac Metal + 7 Portable Chrome WebGPU, all `overload_events = 0`, `timestamp_clamps = 0`) and 10 1:1 native crops from the single final playable build. Verified 17/17 `thrum-clouds --lib`, 61/61 `thrum-render --lib atmosphere`, and `THRUM_MERGE_VERIFY=1 ./dev check`. [Two-target inspection and playables](../../../.orchestrate/evidence/CLOUDS/WP39/README.md) · [Shared optical path and costs](../../../.orchestrate/evidence/CLOUDS/WP39/WP39.3.md)

## WP29 diagnosis: gameplay-cost structure

- 2026-12-10 WP29 diagnosed after it blocked at `build/clouds-f5beb8d3@a30d55a6e` with about 3.5 ms of cloud work at stride two (6.31 ms off, 9.88 ms on, 0.65 ms left with the trace removed). The plan was at fault in three ways. The design's distant density walks a bin's formations for every sample and both keys, which the in-run switching put at about 55% of the sky march, with lighting through the same walk another 30%; a lane mask saved nothing. WP29 also held two renderer rebuilds, a screen and a two-target replay in one session. And the 1.00 ms limit was a planner's figure from a 7.20 ms clouds-off frame that now measures 6.31 ms. [Handoff and measurements](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md)
- 2026-12-10 Design: distant heaped density moves to coarse levels of the weather volume, read at constant cost with erosion at the sample (WP43). Land and mixed blocks with valid history share the sky's refresh phase (WP44). The sky stays at stride two; stride four stair-stepped cloud edges in the 30°/s pan and is not selected. The valley profile's weather-map age of 4 s and Sun-path ages of 1.5, 3 and 6 s, proposed by the WP29 builder, are accepted as governor knobs judged in WP44.2. [Structure](DESIGN.md#gameplay-cost-structure-wp43-wp44-and-wp29)
- 2026-12-10 Budget: the deciding GPU limit is the 8.33 ms frame with clouds on, with the cadence rule unchanged. The cloud cost, measured as the whole-frame rise over the off flanks, is recorded against the 1.00 ms target as a tripwire, following the settings' rule that no speed budget is invented. The three planning allocations (0.45, 0.20, 0.35 ms) become two of 0.50 ms, rays and everything else, because pass intervals overlap on Apple and only those two can be separated.
- 2026-12-10 Items. WP43.1–4 and WP44.1–4 added before WP29. WP29.1 rewritten: it was an inspection that mixed the look with receipts against both limits; it is now a question on the frame screen, the recorded cloud cost and the receipts, and WP29.2 keeps the look unchanged. WP30.1, WP31.1, WP17.7, WP33.1, WP34.1, WP35.1 and WP27.2, with the WP29–31 and WP33–35 quality bars, had "combined cloud mean ≤1.00 ms" as a pass condition; each now requires the 8.33 ms frame and the recorded cloud cost.

## WP43 Distant cloud banks cost one read a sample and keep their form

- 2026-12-10 Built at `de1a64a87`. Four coarse weather-volume levels (200×80, 500×125, 1250×250 and 3000×500 m voxels) follow the two fine levels. The fill writes them from the same formations, life and keys, resampling each formation's profile at the level's voxel size, then packs the three key slots into one RGBA8 texel so one filtered read returns both keys. The march, light taps and Sun path read them in place of the per-sample formation walk; erosion stays at the sample. The walk remains in the fill, the empty-space bounds (now padded by the coarsest contributing level) and the `cloud heaped density reader` quality knob's diagnostic selection. The valley sky is back at refresh stride two. [Evidence](../../../.orchestrate/evidence/CLOUDS/WP43/README.md)
- Verified: `cargo test -p thrum-clouds` on `de1a64a87`; Metal and Chrome takes at stride two share one form digest; distant banks from the coarse levels match the formation-walk diagnostic at the same tick; in-run cost on Metal (coarse 30.22 ms against walk 31.95 ms whole frame under shared load, trace 3.45 against 3.49 ms, fill 0.333 ms a frame mean and 3.52 ms peak, about 77 MiB added). The largest named ray term left is erosion at the heaped sample, about 1.0 of 3.6 ms in a masked run. [Cost record](../../../.orchestrate/evidence/CLOUDS/WP43/WP43.4.md)
- Probable, not proven: most of the remaining trace time is the march's own stepping and level reads. The cost was taken from offscreen capture pass timings, because the attended cadence route needed the panel and the quiet lock was held by main-branch checks.
- For the planner: the 60× lapse shows a whole-frame brightness swing of about 2 EV in 0.2 s when cloud shadow sweeps over the camera. The formation-walk diagnostic shows it at the same ticks, so it belongs to exposure adaptation, not to WP43. The browser capture tool fails takes longer than about 8.5 s in this environment (Chrome's GPU process is terminated with no frames saved, whatever the motion), so the Chrome lapse is recorded as 19 consecutive 8.5 s segments.
- Added optional `seconds` (and `metres` for the walk) to the proving ground's walk and lapse capture takes, so one-minute takes run; the defaults keep the earlier eight-second takes.
- 2026-12-10 WP43 review failed WP43.2 and WP43.3: against the accepted WP39 build `17b48cdf8`, banks softened into pillows, distant banks faded and low-Sun bodies speckled, on both targets. The repair found the inherited WP29 march and lighting cuts (reverted, with the Sun path's base thresholds), a `cloud heaped density reader` knob that never reached the shaders (fixed), and the dense coarse levels' own resolution: 200 × 80 m voxels at 10–19 km soften the sky on either reader. Every coarse-against-walk pair recorded before the knob fix, look or cost, compared two coarse reads and is void. The Metal `Device(Lost)` from 18:35 was a desktop session crash. [Review](../../../.orchestrate/evidence/CLOUDS/WP43-review.md) · [Handoff](../../../.orchestrate/evidence/CLOUDS/WP43-handoff.md)
- 2026-12-10 Design: the coarse levels become sparse. Bricks are resident and filled only where a formation's support reaches, behind a page table for each level, at the same voxels on Metal and in Chrome and inside Chrome's 128 MiB binding. The builder's other two options were turned down. A larger dense level for 10–40 km costs several hundred MiB and leaves Chrome on a reduced set, which is the softness that failed WP43.3. Keeping the formation walk inside about 40 km keeps the walk on nearly every visible sample, since rays enter cloud 8.8–10 km out, so it gives up WP43's saving, and 500 m voxels beyond 40 km still fade thin banks. The builder tries at most two arrangements, then returns to the planner.
- 2026-12-10 Items. WP43.1–4 rewritten for the sparse levels. WP43.2–3 add the 40 m broken pan, because a heavy sky is where the brick pool runs out, and compare two matched frames with the accepted build `17b48cdf8`, as the review suggested, because a comparison inside one build passes whatever degrades both readers. WP43.4 is taken on the inspected build and records the reader that ran in each arm. Glossary: **brick** added, **coarse level** amended.
- 2026-12-11 Main check. `gpu-tests` has failed on main since 10 December on seven `v1-game` tests (the Ground sky reactive mask, the low deck's placed extinction in the overlay, and the five frozen 3D graph comparisons). The script's bisect named `24f97675e` (SHOWCASE WP15), but that commit and the three after it fail only `ground_band_gpu::metal_tall_fog_keeps_sun_attenuation_through...`, which SHOWCASE WP18 (`4633ce182`) has since fixed. The seven first fail at `1d593233c`, the unverified WP29 trial commit, and at every later revision checked; `17b48cdf8`, its parent, passes them. WP45 added before WP43 to repair them. The two retained resources the graph comparison reports as new are the weather volume's profile textures from that commit. The trial also cut the overlay's march (`layer/overlay.wgsl`) and made the overlay keep its committed cube across ticks outside capture (`layer/overlay.rs`). WP43's branch restores the march, lighting and overlay shader in `10a48f581`; whether that clears the reactive-mask test is not known. Plan file trimmed: the WP37–39 cooked-valley assumption is dropped now those are Done.
- 2026-12-11 WP45. Took `10a48f581` from WP43's branch (the march, lighting and overlay back at `17b48cdf8`, with the heaped reader knob applied on every commit); with it the reactive-mask and low-deck placed-extinction tests pass, so they needed only the restored production shaders and settings. The five frozen 3D graph comparisons now leave out the weather volume's two profile textures from `1d593233c` (the retained profiles and the imported far profiles the Sun path samples next to the shape noise), found by a new test-support audit `registry_audit::sampled_volume_pairs`; the cloud test files and the five baselines are unchanged from `17b48cdf8`. Verified: the seven tests pass on Metal (`.orchestrate/evidence/CLOUDS/WP45/`). Coarse levels left to WP43.

## WP44 Land in view and the clouds’ updates cost the frame only when something changed

- 2026-12-11 Built at `d67225462` and `5297efdcc`. Land and mixed blocks with valid history now refresh on the sky's rotating phase and keep each surface stop's transport between refreshes. The surface pass reprojects every stop into the retained frame and takes the nearest matching stop of the same kind in the 3×3 retained neighbourhood: land within 4 % of its distance, sky by nearest sample, and younger than one refresh cycle. A block with any unmatched stop is appended to a rejected list. The sky's phase dispatch traces that list in extra workgroup rows, so the few long silhouette rays overlap the sky's work instead of holding the frame on their own (`layer/land_history.wgsl`, `layer/trace.wgsl`). Cuts, resizes, resets, coverage or type changes, stale weather time and fast low-Sun changes still reject history as a whole. Land in front of the cloud interval and ground medium takes identity before any history read or march. The `cloud cost attribution` knob gains mode 2, which cycles the same arms with land traced every frame as before WP44. [Evidence](../../../.orchestrate/evidence/CLOUDS/WP44/README.md)
- Verified: Metal turn and cuts, 2 m and 40 m pans, one-minute walk and two-minute 60× lapse at stride two, all with form digest `c7a2f84c8a512fac`. Chrome WebGPU turn, cuts and pans: 0 overload events, 0 timestamp clamps. Runs and pairs were measured on a machine at load average 33–92. In-run cost, release 2 m window at 67 %: land rays fell from 11.25 to 1.20 ms of whole frame, and production fell from 54.3 to 42.8 ms. The remaining cloud cost (33.5 ms over clouds off) is the sky march, so the 8.33 ms frame tripwire stays tripped. [Cost record](../../../.orchestrate/evidence/CLOUDS/WP44/WP44.4.md)
- Two findings shaped the design. Keeping history alone saved nothing: one rejected silhouette block in a SIMD group, or alone in a small dispatch after the sky's (Metal runs compute dispatches in order), marches the whole cloud layer and holds the frame for one long ray. And a carry that took only the nearest retained pixel rejected most silhouette blocks, because jitter moves reprojection across the land–sky edge.
- Seen, but present before WP44: the 60× lapse's whole-frame exposure swings (as WP43 recorded), and a thin shadow tail on the near dune in the 2 m pan (WP43's build shows it at the same frame).

## WP46 and WP47, split from WP29

- 2026-12-12 WP29 Blocked, `needs_context`: its fourth session, on main `371bfa948` with nothing committed, measured the 2 m window at 60.4 ms on against 16.9 ms off under shared load (about 20–25 ms clean) and found the local light taps to be about 55% of the trace, with step and early-exit trims inside noise. The 8.33 ms frame needs a trace about ten times cheaper. [Session record](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md), which replaces the 10 December handoff at the same path.
- 2026-12-12 Lead: "split the light cache and the cheaper density sampling into their own work packages before WP29, each a bounded piece a builder can finish and prove in one run, with WP29 keeping the 8.33 ms whole-frame item. Keep the finished WP29 work."
- 2026-12-12 Plan. WP46 (the local light cache) and WP47 (the march's remaining cost) added before WP29. Each is proved by a saving switched inside one run and an unchanged look on Metal and in Chrome, and records the frame as a tripwire; WP29 keeps the 8.33 ms screen. WP29.1's question now requires the cache and WP47's march in production with no diagnostic selection active. The session left no code to keep: what is kept is its record, the diagnostic patch and the bench, which the WP46 and WP47 notes point to.
- 2026-12-12 Design: the cache sits in the air frame in the weather volume's addressing and residency, not in light-space tiles as the earlier sentence had it. The Sun path is already the light-space product, a finer level of it would shear and refill as the Sun moves, and a second residency would give bricks two authorities. It holds only what is free of the view ray, and the fill runs the tap code itself. Reusing taps along a span (−40% in the session) was not selected, because the cache removes the same work without tying a sample's light to its ray. WP47's mechanism is not settled beyond its target shape, because the session's attribution of the non-tap 25 ms was not finished; WP47.1 finishes it first, as WP44.4 did for the work outside the march. Glossary: **local light cache** proposed.

## WP46 Clouds keep their sunlit shoulders and shaded recesses with their light read from a cache

- 2026-12-13 Built at `06c7573d0` and `f1a920bcf`. A lit valley sample reads its local light from the local light cache: three words a node holding only what is free of the view ray. The cache sits beside the fine levels and in a node brick for each slot of the coarse levels' pool, under the weather volume's page tables. It is filled up to 512 bricks a frame by the tap functions themselves, and it is refreshed on new weather keys, on a path direction that moved past its bound, and by the `cloud local light age` knob. The `cloud local light` knob keeps the taps as a diagnostic selection. [WP46.1](../../../.orchestrate/evidence/CLOUDS/WP46/WP46.1.md) · [Cost](../../../.orchestrate/evidence/CLOUDS/WP46/WP46.4.md)
- Verified on Metal, inside one 2 m release window at stride two, with the selection alternating: the frame is 34.36 ms with the cache, 54.86 ms with the taps and 9.47/9.52 ms with clouds off; the trace is 23.2 ms against 43.6 ms. The cache's buffer is 8 884 224 nodes (106.6 MB, 101.7 MiB) in the fair and the broken sky, on Metal and in Chrome. Fallbacks to the Sun path stop at the end of the initial fill in every take on both targets.
- Not met as written: the low deck's samples. WP46.2 and WP46.3 question 8 asks for no lit sample on the Sun path alone after warm-up, but the broken pan counts deck-height samples throughout (Metal 54 M over 217 frames, Chrome 134 M over 186). The deck's density is procedural and lies outside the weather volume's residency, so the cache has no voxel there by design. No visible difference against the taps was found (36.3 dB sky half, with no deck-shaped region in the difference map). For the planner: accept deck samples on the Sun path, counted apart, or make the weather volume resident where the deck reaches. [WP46.2](../../../.orchestrate/evidence/CLOUDS/WP46/WP46.2.md) · [Handoff](../../../.orchestrate/evidence/CLOUDS/WP46-handoff.md)
- Probable, not proven: the largest remaining term of the trace is the march's own density stepping. WP47.1 attributes it.
- 2026-12-13 Plan: deck samples stay on the Sun path. WP46.2 and WP46.3 question 8 asked for no lit sample on the Sun path alone, which the procedural deck outside resident bricks cannot meet, because the cache has no residency of its own. The question now asks what it protected: no fallback sample after warm-up, no fine level or resident brick left waiting for light, no deck sample in a sky without a deck, and on Metal a broken pan whose deck matches the tap selection. Making deck-covered bricks resident was not chosen: it adds bricks, bytes and fill to every sky with a deck, with about 26 MiB of Chrome's binding left, for no difference found against the taps. [Handoff](../../../.orchestrate/evidence/CLOUDS/WP46-handoff.md)
- 2026-12-13 Answered the amended WP46.2 and WP46.3 from the existing takes. Both targets meet the new question 8. Fallback samples stop at the end of the initial fill. No fine level or brick is left waiting at the end of any take. The fair pans count no deck samples. For question 9, the broken pan's cache frame, matched against the taps at tick 0, differs at 36.5 dB on the sky half (the earlier pairing used taps tick 41), as billow texture with no deck-shaped region. Two diagnostic builds, not merged, settle where the deck is. One draws every deck sample red: no red pixel in 173 frames. The other, a control, draws every cache-lit sample red: about 284 000 pixels a frame. So the deck samples in this sky carry no visible light. WP46.4 now shows the selection per arm from an alternating T2 take on the same binary. [WP46.2](../../../.orchestrate/evidence/CLOUDS/WP46/WP46.2.md) · [WP46.4](../../../.orchestrate/evidence/CLOUDS/WP46/WP46.4.md)
- 2026-12-13 From the lead, 13 December 2026, on the code review of 12 December: "The outcome is work packages that fix the must-fix tier, in the modules that own the code, placed ahead of those modules' unfinished feature work." Planned WP48 between WP47 and WP29 for finding SC3-1 ([track 12](../ARCHITECTURE.md#track-12-the-code-review-of-12-december)): `scripts/cloud_cost.py` leaves
  a tripwire that trips open until the builder has written what was found. Not planned here: CL3-1 and CL1-1, in the
  track's second round for this module's planner; WP46 and WP47 have changed the files they name. One assumption
  added.
- 2026-12-13 The plan file was over its 1,500 words. WP46 is Done and now shows as done with its review. Its note
  held the valley's cook command: `target/release/thrum-cook cook examples/v1-game/assets/showcase
  tmp/clouds-wp46/store/valley`. WP48's note is cut to its design link.
- 2026-12-13 From the lead, round two of the code review of 12 December: "Plan work packages that fix this module's must-fix findings, placed ahead of its unfinished feature work." CL3-1 and CL1-1 were read against main at `3f27d591c` and both stand: `sun_path.rs` is unchanged since the review, and WP46 and WP47 changed `layer.rs` around the two triggers and not the triggers. Planned WP49 (CL3-1), WP50 (CL1-1, weather) and WP51 (CL1-1, the Sun) between WP48 and WP29.
  Grouped by cause, one rule each: [a changed placed map ages the Sun's path](DESIGN.md#a-changed-placed-map-ages-the-suns-path-and-never-refills-it-wp49), and [a global change is judged across the refresh cycle](DESIGN.md#a-global-change-is-judged-across-the-refresh-cycle-wp50-and-wp51). CL1-1 is two work packages because weather and the Sun have different scenes to judge.
  No medium finding shares a fix or a cause with either: CL1-2, GAP7-2 and CL2-5 touch the same files for other reasons and stay in the medium round. The plan file is at its 1,500 words; four notes were cut to a link.
- 2026-12-13 CLOUDS design review, Must Fix 1. WP51 now requires a full sparse refresh cycle with corrected or bounded history during rapid sunset.
  Each full trace for continuous Sun motion needs a replay showing the defect it prevents and its cost.
  Took all three WP49–50 suggestions. [Revision details](../../../.orchestrate/evidence/CLOUDS/design-revision-df6a877e1.md)

- 2026-12-13 WP52, valley showcase finding confirmed by the lead at `93c996a17`. “Against shipped high-end games' skies, edges should vary in transparency, the interior should hold detail at several scales, and rim brightness should follow the illumination, not run as a uniform outline. The warm, translucent underside is good; keep it. Judge thin and thick areas against a natural cumulus at held exposure, in motion and at native scale.”
  “Keep within the cost WP47 sets: an expensive gain becomes a quality setting, never a cut. This is about the look, not a known technical fault, so the work package should find the cause first.”
  Reviewed both crops. WP52 follows WP47 and the queued review fixes so WP29 measures the corrected sky.

## WP47 The cloud march spends its time only where cloud is, and the sky looks the same

- 2026-12-13 The merged march skips clear spans from the sparse page tables and an eight-byte occupancy mask for each brick slot. It reads detail noise only for the procedural column. The droplet phase uniform frees the storage binding needed to fit the portable eight-buffer limit. The renderer landed through `93c996a17`.
- Verified on the assertion-free shared virtual display at 1920×1080 with 67% draw, TAAU, the local light cache and stride two. Under load, production fell from 27.45 to 26.07 ms of whole-frame GPU time and from 15.56 to 13.49 ms of trace time. Lighting arithmetic, the largest before difference, fell from 6.43 to 4.29 ms. The largest remaining diagnostic difference is traversal. Conservative per-tile occupancy bounds are the next reduction. [WP47.1](../../../.orchestrate/evidence/CLOUDS/WP47/WP47.1.md)
- Verified on Metal and portable Chrome that the matched banks keep their form, margins, opacity, lighting and motion through the pans, descent and lapse, including the floor walk on Metal. All 23 Chrome takes report zero overloads and timestamp clamps. [WP47.2](../../../.orchestrate/evidence/CLOUDS/WP47/WP47.2.md) · [WP47.3](../../../.orchestrate/evidence/CLOUDS/WP47/WP47.3.md)

- 2026-12-13 WP47 review follow-up. Restored variable droplet tables by binding the fixed hemisphere light as a uniform. Restricted retained highlights to contributing sky samples. During accelerated weather the cache refreshes visible nodes using the previous view’s requests.
- Verified 15 and 16 rows on Metal, the portable binding layout with placed volumes and fog, seven [Metal takes](../../../.orchestrate/evidence/CLOUDS/WP47/WP47.2-recheck.md) and 23 [Chrome takes](../../../.orchestrate/evidence/CLOUDS/WP47/WP47.3-recheck.md). The old dot grid and vertical wipe did not recur. [Controls and limitations](../../../.orchestrate/evidence/CLOUDS/WP47/repair-notes.md)

- 2026-12-14 WP47.1 remeasured after the lighting and history repairs. Matching the five diagnostic arms by tick and reversing the run order gave 31.35 → 28.47 ms for the mean production frame median under load. Lighting fell from 6.40 to 6.09 ms using adjacent switches. Traversal leads at 6.54 ms. Both timing targets remain missed. [Metal measurements and limits](../../../.orchestrate/evidence/CLOUDS/WP47/WP47.1-recheck.md)

- 2026-12-13 WP52.4, design review Must Fix 1. The noon comparison could miss low-Sun lighting work.
  The design and item now tie each symptom to timed samples and require a matched descent or walk
  replay where noon misses the correction. Each view compares the integrated default with the
  correction disabled under the same load. Costlier gains stay selectable. WP29 keeps the frame limit.
- 2026-12-14 Main `gpu-tests` diagnosis: the three named `v1-game` failures are already repaired on main (`sprite_scene_3d_control` by WP45 at `f794db0db`; `clouds_directed_gpu` and `clouds_depth_contract_gpu`, regressed by WP46's ninth storage buffer at `f3b8b2b97a1e`, by WP47 at `efc3e8b6b`, verified passing on `86c5bf423`).
  In `86c5bf423`'s workspace run the two remaining `UNJUDGED` 60 s timeouts under load are `thrum-clouds` `shade::tests::heaped_knobs_reach_the_submitted_recording` (`[258, 258]` prepared twice) and `thrum-clouds::it` `between_centres_gpu::anchored_bank_reaches_the_submitted_view_and_sun_on_the_same_key` (`[66, 66]` × 3 frames at 5 m step). Planned WP53 ahead of WP48 to put both on small targets so `gpu-tests` passes under load ([design](DESIGN.md#the-heaped-knob-and-anchored-bank-checks-on-small-targets-wp53)).
- 2026-12-14 CLOUDS design review at `3ecba15d9a60` ([review](../../../.orchestrate/evidence/CLOUDS/design-review.md)), two Must Fix findings on WP53:
  - Must Fix 1 (wrong mechanism and pipeline-change prohibition): both tests already dispatch ~1,000 rays (`Stops::SparseSky` halves `render_extent`), and `anchored_bank` finishes in `0.580 s` once `MetalCompilerService` has cached its shaders (`203401`). Replaced the ray/volume-sizing diagnosis and the prohibition on pipeline/shader-composition changes in [DESIGN.md](DESIGN.md#plume-shader-compilation-in-the-cloud-device-checks-wp53), [PLAN.md](PLAN.md) and `WP53.1` with live-only `Layer` and `SunPath` pipeline compilation (`Layer::new` skips `fill_light_cache` and folds disabled cache reads when `!light_cache.enabled`, skips `trace_sky`/`trace_surface` at `refresh_stride == 1` while keeping gameplay `refresh_stride > 1` pipeline closure and `EffectHistory` stride upgrades, folds compile-time `Stops` and coarse-level presence, and `SunPath` compiles `ground` and `far` outside the `WEATHER_SHARED_KEYS` volume-density module) plus skipping `Observed`'s `diagnostic::Probe` when stage observation is unused and running `heaped_knobs_reach_the_submitted_recording` across both `local_light` selections on one small-extent host, while keeping rendered cloud output unchanged.
  - Must Fix 2 (invented `3.0 s` isolated and `20 s` loaded gates): removed both invented sub-60 s thresholds from `DESIGN.md`, WP53's `quality_bar` and `WP53.2`; `WP53.2` now records before-and-after created-pipeline counts and preparation-versus-execution phase timings and requires `./dev gpu-tests -p thrum-clouds` under recorded concurrent builder load to pass every selected case on its first attempt inside `.config/nextest.toml`'s 60 s guard with no timeout, retry or `UNJUDGED` verdict.
  - Suggestions 1 and 2, both taken: folded `placed_shade_gpu::local_volume_traversal_keeps_placed_cloud_and_shadow_in_clear_weather` (`52.26 s` and `56.78 s` on uncached `WEATHER_SHARED_KEYS = true` compilation) into WP53's design, `WP53.1` check and `WP53.2` record; updated WP29's note in `PLAN.md` to `Integrate WP43–53 and measure the running sky`.
- 2026-12-14 CLOUDS design review at `bff9c4b48169` ([review](../../../.orchestrate/evidence/CLOUDS/design-review.md)), one Must Fix finding on WP53:
  - Must Fix 1 (`EffectHistory` Play-phase pipeline compilation): `FrameHost::prepare_extracted` commits quality knobs in `CreationPhase::Play`, so compiling `trace_sky` and `trace_surface` on a `"cloud refresh exponent"` (`EffectHistory`) upgrade violates Play-phase pipeline closure ([VISION](../VISION.md) Decision 8 and G4, [CONTRACTS](../../design/CONTRACTS.md) C04/C06). Removed the `EffectHistory` pipeline-preparation requirement from [DESIGN.md](DESIGN.md#plume-shader-compilation-in-the-cloud-device-checks-wp53) and `WP53.1`: a `Stops::SparseSky` layer prepared at `refresh_stride == 1` now keeps `trace_sparse` `None` for its lifetime (since `self.trace` and `resolve_sparse_sky` already execute sparse sky tracing at `stride > 1` whenever `trace_sparse` is `None`), while `refresh_stride > 1` compiles `trace_sparse` up front at `Layer::new`.
  - Suggestion 1, taken: clarified in `DESIGN.md`, WP53's `quality_bar` and `WP53.2` that ambient runnable-thread load on the 14-processor Mac is sampled alongside the `./dev gpu-tests -p thrum-clouds` run in the WP53 evidence note (recording whatever machine load is present rather than expecting `./dev gpu-tests` stdout—which only probes load on a timeout retry—or requiring busy sibling builders).

## WP53 The plume cloud device checks compile only the pipelines they run, and the hourly GPU check stops timing out on them

- 2026-12-14 Added compile-time `WEATHER_HAS_COARSE`, `SPARSE_STOPS`, and `LIGHT_CACHE_ENABLED` folding in `WeatherVolume`, `Layer`, and `SunPath`; skipped compiling `fill_light_cache` (and omitted `light_cache.wgsl`) when `!light_cache.enabled()`; compiled `fill_light_cache` from its own module (`light_cache_fill.wgsl`) when enabled; left `trace_sparse` `None` (omitting `trace_sky`, `trace_surface`, and `land_history.wgsl`) when `Stops::SparseSky` is prepared at `refresh_stride == 1` while keeping up-front `trace_sparse` compilation at `refresh_stride > 1` and zero Play-phase pipeline compilation; split `SunPath`'s density-free `ground` and `far` passes into `sun_path/compose.wgsl`; gated `diagnostic::Probe` on stage observation; and moved `shade::tests::heaped_knobs_reach_the_submitted_recording` onto one small-extent host stepping `quality::LOCAL_LIGHT` across `0` and `1` without rebuilding pipelines. Added `thrum-render/creation-counters` to `thrum-clouds` `[dev-dependencies]` so `./dev gpu-tests -p thrum-clouds` builds and runs `capabilities_gpu` with zero missing cases, and added CPU `naga` validation for all `trace_shader` and `fill_light_cache` variants (`layer::tests::trace_shader_variants_validate_and_omit_dead_entry_points`).
- Verified: `./dev gpu-tests -p thrum-clouds` passed all 54/54 selected cases on the first attempt (`84.5 s` wall, `23.24 s` execution, zero timeouts, zero retries, zero `UNJUDGED`) under `47.4` mean / `123` max runnable threads on 14 processors (`heaped_knobs` `22.35 s`, `anchored_bank` `5.04 s`, `heaped_column` `6.99 s`, `local_volume_traversal` `15.04 s`), with bit-identical `anchored_bank` view transmittance (`0.01363372802734375`) and Sun optical depth (`5.00390625`). [WP53 evidence](../../../.orchestrate/evidence/CLOUDS/WP53/WP53-evidence.md)

## WP48 A cloud cost tripwire that trips is answered by what its builder found, and never by the script

- 2026-12-14 Removed all script-written tripwire explanations and dispositions from `scripts/cloud_cost.py` across all 12 cost scenes (`shade`, `first-frame`, `low-sun`, `placed`, `decks`, `overcast-lit`, `range`, `library`, `mist-near`, `mist-far`, `mist-day`, `sea`). `record` writes numerical measurements with tripped flags left `open` (`disposition_origin: "builder"`), and `check` fails naming the scene, row, and each open flag until the builder supplies non-empty `found` and `follow_up` entries in `<record-stem>-dispositions.json` beside the record. Stale and empty dispositions are refused; clean records need no companion file; all 12 pre-WP48 fixtures in `tests/fixtures/clouds/` keep their text marked `disposition_origin: "script"` and still check. Registered `scripts/test_cloud_cost.py` in `tools/xtask/src/selection/suites.rs`.
- Verified with `python3 -m unittest discover -s scripts -p test_cloud_cost.py -k disposition` (11/11 passing), all four `scripts/cloud_cost.py refuse` scenes, `cargo test --locked --offline -p xtask selection` (28/28 passing), and an AST string-literal audit of `scripts/cloud_cost.py`. [WP48 evidence](../../../.orchestrate/evidence/CLOUDS/WP48/WP48.md)
- 2026-12-15 WP48 review fixes. Addressed all four Must Fix findings and Suggestion 5 in `scripts/cloud_cost.py`: (1) `check` now measures all six arms (`alternatives=True`) on `first-frame` and `low-sun`, matching `record` and `WP17.5`; (2) `refuse_incomplete_mist_far`, `refuse_incomplete_mist_day`, and `sea_cost('refuse', ...)` now take the active `record_path` and handle post-WP48 builder-disposed records as well as pre-WP48 legacy fixtures; (3) `check` persists closed `tripwire_dispositions` (`found`, `follow_up`, `source`) back to the record file on disk (never overwriting it with an open fresh run) and includes them on stdout across all 12 scenes; (4) `check` enforces builder dispositions against the saved record on disk and validates the fresh re-measurement for measurement integrity only (`require_dispositions=False`), so all 12 pre-WP48 fixtures still check via the CLI and answered post-WP48 records do not drift under varying GPU load; (5) `follow_up` must name a work package or plan item (`WP\d+` or plan path/file). Verified with 14/14 passing CLI lifecycle and disposition unit tests in `scripts/test_cloud_cost.py` (`1.04 s`) and all four `refuse` commands. [WP48 evidence](../../../.orchestrate/evidence/CLOUDS/WP48/WP48.md)

## WP49 Moving the camera no longer refills the Sun path under placed clouds

- 2026-12-15 Extracted `SunPath`'s frame scheduling state into `crates/thrum-clouds/src/sun_path/schedule.rs` (`SunSchedule`), tracking a monotonic placed-map revision and per-row placed revision alongside `RowStamp`. Outside a capture frame, a placed-map change alone never refills a level: advancing ticks refresh rows on their normal cadence, and repeated ticks (`EffectStep::Keep`) write at most one tick's strip (`placed_strip_rows`) while any row is older than the latest placed-map revision, ordering writes by `(tick, row_placed)` so paused strips rotate cleanly around the ring and stop once every row is fresh. Lease changes (`Shapes::history_invalid`), Sun jumps over the bound, moved windows, resets, and capture frames still refill in their frame. Added three CPU `placed_rows` tests in `crates/thrum-clouds/src/sun_path/tests.rs` (registered as `cpu` in `.config/device-tests.tsv`), updated `paused_camera_uses_the_current_placed_form_and_sun_windows` and `local_volume_traversal_keeps_placed_cloud_and_shadow_in_clear_weather` in `crates/thrum-clouds/tests/placed_shade_gpu.rs` to step one strip turn and assert no frame on the way refills while still-camera frames write zero Sun-path work and window shifts still refill in one frame.
- Verified: `placed_rows` CPU tests (3/3 passing), `THRUM_MERGE_VERIFY=1 ./dev check` (202/202 CPU tests, Clippy workspace/wasm/feature-tests, rustfmt, repo guards, doc tests, script suites), and Metal GPU tests (`placed_shade_gpu` 6/6 passing including `paused_camera_uses_the_current_placed_form_and_sun_windows` and `local_volume_traversal_keeps_placed_cloud_and_shadow_in_clear_weather`, plus 53/54 on the full `thrum-clouds` GPU suite prior to the `local_volume_traversal` strip-turn update). [WP49 evidence](../../../.orchestrate/evidence/CLOUDS/WP49/WP49.md)

## WP50 A weather change keeps the sky's sparse refresh

- 2026-12-16 Replaced the per-frame bit-exact `coverage_or_kind_changed` full-trace trigger and `last_delta * (s² − 1)` weather-age estimate in `crates/thrum-clouds/src/layer.rs` with a committed-submission cycle ring (`crates/thrum-clouds/src/layer/refresh.rs`, `RefreshCycle`). Evaluates actual submitted `(weather_time, coverage, kind)` across the active refresh cycle (`s² − 1` submissions back, up to 15) with graded responses: keep stride and history within tolerance (`WEATHER_BOUND_TOLERANCE = 0.015`, `WEATHER_AGE_TOLERANCE_SECS = 0.75`), keep stride with neighbourhood-bounded history (`cloud.temporal.x = 2` in `layer/resolve.wgsl`) for continuous changes over tolerance, drop history on stale weather time (60× lapse), and force a full trace without history on discontinuities (`WEATHER_JUMP_TOLERANCE = 0.25`) returning to sparse refresh on the next submission. Exposed read-only `rejected_blocks` buffer handle on `SkyProducts` and added `WeatherRamp` to `examples/v1-game/src/window/capture/cloud_take.rs` for WP50.2/WP50.3 captures.
- Verified: 5/5 device-free `refresh_cycle` CPU tests (`0.00 s`), 24/24 `thrum-clouds` CPU lib tests (`0.14 s`), and `THRUM_MERGE_VERIFY=1 ./dev check` (207/207 CPU tests, Clippy workspace/wasm/feature-tests, rustfmt, doc tests, script suites, repo guards). On Metal (2 m release window, `1920×1080`, 67% draw, `643×362` cloud layer, TAAU, stride 2, `form_digest: 44214ab293605ce483b55c8d2b609a6f9154c1c167ecd2c2bdac5aefc7ea9fe2`), still and panning fair→overcast→fair takes stayed sparse on every frame (0 full traces) with no 2×2/4×4 lattice, doubled edges, or pops. Before/after 2 m release cost: ramp full traces dropped from 47/49 (`225,639` mean rays, `79.100 ms` whole-frame GPU median at load 175–178) to 0/68 (`58,191.5` rotating-phase + `96.5` rejected land/mixed = `58,288` mean rays, −74.2%, `40.072 ms` median at load 125–134). Noted pre-existing WP46 `LightCache` 288-frame fine-level sweep lag during overcast→fair recovery (present in stride 1 and stride 2 alike). [WP50 evidence](../../../.orchestrate/evidence/CLOUDS/WP50/WP50.md)
- 2026-12-16 Review fix for WP50.2 ([review](../../../.orchestrate/evidence/CLOUDS/WP50-review.md)): (1) In `crates/thrum-clouds/src/layer/resolve.wgsl` (`resolve_sparse_sky`), initialized untraced texel `age` to `age_limit` instead of `0.0` so untraced texels never reset their age, and replaced the unconditional `motion < 0.5` box-clamp with smooth opacity-, radiance- (`rgb_diff`), and motion-gated blending back to bilinear `sample.transport`, eliminating 2×2 staircase blocks during fair↔overcast ramps; (2) in `crates/thrum-clouds/src/layer/light_cache.rs` and `crates/thrum-clouds/src/layer.rs`, threaded `weather_changing` into `light_cache::Frame` so visible light-cache bricks refresh during active weather ramps instead of leaving overcast-dark clouds and a sweeping vertical seam; (3) switched `WeatherRamp` preset triggers and pan yaw in `examples/v1-game/src/window/capture/cloud_take.rs` and `capture.rs` to deterministic 60 Hz simulation ticks so stride-2 and stride-1 captures match on exact ticks, coverage, kind, and yaw. Re-verified on Metal (`form_digest: b0c0024e50a018fd889744adc2c0fb3d254130973999826e28abeba2a0eff8d6`): still (307 frames, 0 full traces) and pan (312 frames, 0 full traces) match stride 1 cleanly across low-deck, mid-ramp, and settled-fair pairs with zero 2×2 blocks, zero stale overcast lighting, and zero seams; 54/54 `thrum-clouds` GPU tests (`80.3 s` wall) and 5/5 `refresh_cycle` CPU tests pass. [WP50 evidence](../../../.orchestrate/evidence/CLOUDS/WP50/WP50.md)

## WP51 A moving Sun keeps the sky's sparse refresh

- 2026-12-16 Moved Sun-direction sparse-refresh gating off the per-frame `sun_lighting_changed` full-trace trigger in `crates/thrum-clouds/src/layer.rs` and onto `RefreshCycle` (`crates/thrum-clouds/src/layer/refresh.rs`), tracking actual committed `sun_direction` across the active refresh cycle (`s² − 1` submissions, up to 15) with tolerances `SUN_LOW_Y_CEILING = 0.22`, `SUN_ANGLE_BOUND_TOLERANCE = 0.008 rad`, `SUN_LOW_Y_BOUND_TOLERANCE = 0.0015`, and `SUN_ANGLE_JUMP_TOLERANCE = 0.08 rad`. Threaded `sun_over_tolerance` into `LightCache` `refresh_visible` so visible local-light bricks stay current during rapid low-Sun descents, added the `±0.02 * fresh_rgb` opaque-interior shadow-straddle limit to the `bound_history` branch of `resolve_sparse_sky` (`crates/thrum-clouds/src/layer/resolve.wgsl`) after native 1:1 crop inspection caught a subtle `2×2` block in a shaded 3° core, exposed read-only cycle/phase/Sun telemetry on `SkyProducts`, and added deterministic tick-driven `SunDescent` to `examples/v1-game/src/window/capture/cloud_take.rs`.
- Verified: 5/5 device-free `sun_cycle` CPU tests (`0.00 s`, replaying the literal Metal WP51.2 `sub_id 102..=108` sequence) and 5/5 `refresh_cycle` tests; 54/54 `thrum-clouds` GPU tests (`25.55 s` execution, `80.59 s` wall under `lock gpu`); and Metal release captures (`1920×1080`, 67% draw, `643×362` cloud layer, TAAU, `form_digest: b6ab1c072fa99b4cd4e7107f06ac2002d21ee70472c44d53fd6f9fd16cc8740b`) of the WP39 low-Sun descent (`11.03° -> -4.87°`, 162/162 frames at `stride 2`, 0 full traces, 118 consecutive over-tolerance low-Sun submissions including phases `1, 2, 3, 0` in turn at `58,285.3` mean total rays) and 60× sunset lapse (`25.43° -> -4.35°`, 140/140 frames at `stride 2`, 0 full traces, `58,422.1` mean total rays), matching stride-1 exact-tick pairs at 10° (`tick 283`) and 3° (`tick 492`) with zero lattice or stale light. [WP51 evidence](../../../.orchestrate/evidence/CLOUDS/WP51/WP51.md)

## WP52 Thin wisps break up and thick clouds show layered relief

- 2026-12-16 Matched fixed-pose controls (`stride 1` vs `2`, `local_light` cache vs taps, `heaped_reader` coarse vs formation walk, and moving only the Sun `14.5 h` vs `17.85 h` on the frozen sunset bank) on `ce66d471e` ruled out sparse reconstruction and coarse weather-volume voxels as primary causes and traced all three WP52 symptoms to: (1) `PLUME_EDGE_FLOOR` + high weak-profile `PLUME_COHERENCE_RANGE` + zeroed distant `fine_weight` creating solid daylight wisps and an unbroken outer perimeter skirt, (2) uniform perimeter lighting in `cloud_valley_low_source` and `cloud_daylight_source` producing the pale contour around shaded masses even at `14.5 h`, and (3) flat interior density and `2×voxel` light-cache probes leaving thick bodies smooth. Packed the already-computed `b8`/`b20`/`b50` Worley octaves into `shape_noise.rgba` (`.r` unchanged, full 4-channel mip chain, zero extra bytes or reads), reused `.g`/`.b` in `plume_threshold` beyond 7 km, removed `PLUME_EDGE_FLOOR` and raised thin-wisp feathering power in `material.wgsl`, modulated interior billow relief and Sun-exposed perimeter gating in `trace_library.wgsl`, and added the `cloud billow detail` knob (`THRUM_CLOUD_BILLOW_DETAIL`, `0` disabled control / `1` default) packed into bit 3 of `cloud.volume.w` (`BillowDetail` enum).
- Verified: `THRUM_MERGE_VERIFY=1 ./dev check` (212/212 selected CPU tests, exact-baseline guard, repository guards, rustfmt, workspace/wasm/feature Clippy, doc tests); `./dev gpu-tests -p thrum-clouds` (54/54 passed under `lock gpu`); Metal (`apple-tile`, `1920×1080`, 67%, stride 2, TAAU) and portable Chrome WebGPU (`1920×1080`, stride 2, TAAU, 0 overloads/clamps) unmarked realtime descent and walk sequences plus before/after and adjacent fixed poses; and 10-arm capture-off Metal cost brackets at 2 m noon (`35.090` enabled vs `34.725 ms` disabled mean, `+0.365 ms` inside off-flank drift `0.253 ms`; `p95` `-0.353 ms`) and 2 m sunset (`cloud trace` `20.751` vs `21.153 ms`, `-0.402 ms`; `cloud compose` `21.313` vs `21.741 ms`, `-0.428 ms`; `p95` `-0.408 ms`), with selectable live taps (`cloud local light = 1`) timed separately (`+24.713 ms` noon / `+10.731 ms` sunset) and `1.00 ms` / `8.33 ms` tripwires recorded. [WP52 evidence](../../../.orchestrate/evidence/CLOUDS/WP52/WP52.md)

## WP54 and WP55, split from WP29

- 2026-12-16 WP29 blocked (`needs_context`) in session 5 on main `afbaf8ab2` (WP43–53 integrated, nothing committed): repeated 2 m `1920×1080` 67% capture-off Metal screens under shared `gpu` load measured `22.425` and `35.018 ms` whole-frame medians (`+12.98` and `+16.24 ms` cloud-cost means over off flanks, `~8.1–8.5 ms` clean). In-run attribution split `11.091 ms` `cloud trace` into traversal and stepping (`6.348 ms`, 57.2%, at parity with `FormationBounds` `11.127 ms`), cached lighting (`2.131 ms`), density/page reads (`1.326 ms`), erosion reads (`0.838 ms`) and fixed setup/`fill_light_cache` (`0.448 ms`), while `MarchSkipped` sat `~2.06 ms` above `NoCloudPasses` (`cloud compose` and fixed dispatches) and `cloud weather volume` ran on 317/328 submissions (`0.985–1.427 ms` median) at `wind = 0`. [Handoff](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md)
- 2026-12-16 Plan: added WP54 (eroded-threshold occupancy, coarse ray/tile bounds, clear-to-cloudy-only silhouette refinement with progressive interior step growth, and lean cache/aerial sample reads) and WP55 (column-batched brick fills with fused workgroup occupancy preserving the 30-tick / 15-tick key contract, occupied-only `LightCache` sweeps, and tile-classified `draw_indirect` `cloud compose`) ahead of WP29. Updated WP29.1 to require WP52's billow detail and WP54–55 in production with no diagnostic selection active; shrunk WP48–53 in `PLAN.md` to their review links. [Design](DESIGN.md#gameplay-cost-structure-wp43-wp44-and-wp29)

## Convective weather

- 2026-12-16. The owner asked for approaching fronts, towering storms, rolling clouds and clearing skies. Keep the existing fair-weather work and shared Sun products. The new [convective profile](DESIGN.md#a-storm-moving-across-the-valley) starts with a headless field and point queries. Test the same geography in motion next. No change to the forest rain receipts.
- 2026-12-16. The [moving field](DESIGN.md#cost-and-ownership) uses one deposited bank for illumination, shadows, reflection and visible transport. In the first crossing the underside developed bright ledges where lit clear cells mixed with a dark base. Weighting the filtered light by local mass and keeping fine density inside cloud support removed those ledges in the same view. The camera still needs to see more relief underneath. The profile remains opt-in.
- 2026-12-16. Upper ice follows the wind as the storm decays. Rain detail follows the fall and drift of the shower. The first matched 1080p [capture-off series](../../../.orchestrate/evidence/CLOUDS/sky-16/timing-06.md) shows a real cost difference between quality levels and large changes in control frame times during builds. A later view into the Sun exposed a pinpoint through opaque cloud on both devices. The previous shader failed a Metal contrast test and the correction passed it. Matched Metal and Chrome captures show the core hiding the Sun. These are development samples. The clear intervals still lack a convincing surrounding sky.
- 2026-12-17. The [surrounding air](DESIGN.md#the-air-surrounding-the-storm) produces shallow cloud independently of the storm's life cycle. The first sea crossing retains patches of Sun and cloud over the horizon as the front moves inland. A slower surface heating rate over water gives a different turnover time. The larger rolls and their movement under lighting still need work.
- 2026-12-17. The line and shallow convection now send different motion to scene reconstruction. Their contributions follow extinction along the ray. A stopped tap no longer colours open sky near a ridge. Ten matched Metal views kept the same storm silhouette. The [first cost comparison](../../../.orchestrate/evidence/CLOUDS/sky-16/timing-08.md) under load found similar tracing cost and higher median composition time in the two runs with the new depth and drift filtering. This is a correctness change on both recipes. A speed improvement is unproven.
- 2026-12-17. [Light from below](DESIGN.md#a-storm-moving-across-the-valley) now uses the same Sun shadow as the receivers. Its quadrature follows cloud quality. A first [timing comparison](../../../.orchestrate/evidence/CLOUDS/sky-16/timing-09.md) placed most of the additional cost in tracing and lighting. The Chrome pass through the storm, the six twilight views and the sea comparison on Metal show coloured cloud faces and a modest lift under the shelf. The middle of a dark deck remains too smooth.
- 2026-12-17. [The rolling head](DESIGN.md#a-storm-moving-across-the-valley) now carries condensate up and back into each feeder. A first cross-section left isolated beads on the return. Including the projected arc closed those gaps. [Metal sea passage at 60×](../../../.orchestrate/evidence/CLOUDS/sky-16/metal-sea-10.mp4) shows the rising edges ahead of the rain and the shadow moving over the sea. The underside still loses too much structure between 11 and 15 seconds. The 34 ms capture interval bounds recording cadence. Use capture-off records for performance.

## Lake crossing

- 2026-12-20. The [pressure and trim comparison](../../../.orchestrate/evidence/CLOUDS/crossing-light/research/README.md)
  separates the incident waves, the travelling response and the static dent.
  The original straight run produced nearly the same trough as the turn.
  Applying the vertical reaction across a submerged waterplane reduced it.
  Feeding the projected pressure head into all six stations brought the
  transom down. Median speed through the turn stayed at 4.75 m/s.
  During seconds 5–7.5 the absolute difference from the wake at the stations

  reached 4.5 cm on the first hull and 7 cm on the second. The projection
  assumes still deep water. A trial taking the depth under each source
  improved the following hull but increased the lead hull error. Keep bank
  and current response open. The next comparison needs the work shed into
  foam, spray and the roughness of the trail.

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  Dropped by the owner: WP25, WP30, WP31 and WP33 to WP36. WP17, WP27, WP29 and WP32 now time the whole scene.
  WP56 (the review's two cloud trials) is new and the only release package here. WP54 and WP55 are unchanged and are marked
  later until it reports. Checked against main: no commit since 16 December touched the fair-weather march they improve.

- 2026-12-22 Plan: revised after the first design review since `445afe8a031e` (two Must Fix). [Detail](../../../.orchestrate/evidence/CLOUDS/design-revision-2026-12-22.md)
  1. WP56.2 now compares the two marches' own costs, at River Bend's settings, and may answer "cannot tell".
  2. WP17 and WP27 share [one timing protocol](DESIGN.md#gameplay-cost-wp177). A miss of 8.33 ms is recorded and stops neither. WP29.1 drops the second extent.
  Five of the six suggestions were taken. Moving the boat material needs `WATERS`' files. The plan's notes on the crossing moved to the design.
