# VEGETATION log

- 2026-12-05 The [owner’s forest goal](../../design/NEXT-GOAL-FOREST-SHOWCASE.md) asks for “something properly beautiful with high end assets” Added WP1, WP2 for the running forest.

- 2026-12-05 FOREST-ASSETS design review, Must Fix 1 and 2. VEGETATION consumes the delivered octahedral views for stand transitions and reads the family's paired linear wind mask through each deforming mesh's first UV set. The same channel meanings apply to the WP1 specimen and the WP2 delivery.

## 2026-12-05 forest design review

1. WP2.1–2 now compare a reflection-only asymmetric crown to the same tree observed from the reflected eye on each target. The design specifies selection, projected size and atlas direction per requested view.
2. FOREST-ASSETS WP2 defines and bakes the pinned family. The cooked UV0 preserves each branch's wind-mask address through welding and reordering. The family supplies each atlas tile's direction, orientation, depth scale and normal encoding. FOREST-ASSETS WP2.3 checks the restore against the master. VEGETATION WP2.6 follows the same branches and crown views through the renderer.
3. WP2.1–2 trace a committed wind reversal to the stand and relight the same near and far crowns from sunset to morning.
4. WP2.3 compares the deformed tip and its low-Sun shadow with culling bypassed at their respective selection boundaries.
5. WP2.4 observes C07 motion or explicit invalidity after a skipped acquisition and invalidity for newly covered impostor pixels without prior correspondence.
6. WP2.5 opens a sightline through a terrain planting mask and an adjoining scene exclusion band, and checks tree and ground-cover roots and identities on the surviving slope.
7. WP1.3 compares repeated, overlapping crowns at walking height. WP2.7 records inside-stand, crossover, grazing ridge and reflected pool workloads on both targets, including host load and whole-frame cost. SHOWCASE WP17 retains cadence qualification.

Took the close-range reference suggestion. The evening walk towards Mount Shann in Red Dead Redemption 2 puts trunks, branches and shadows at the specimen's viewing distance. The trail-to-skyline reference remains in WP2.

## 2026-12-05 pool mirror review

Must Fix 1. A river chart alone supplies no candidate mirror plane. WP2 now uses a visible fixed-level basin in the vegetation proving ground. WP2.1 and WP2.2 identify the submitted slot at the basin’s level and compare the off-screen crown on the water with the same tree from the reflected eye. WP2.7 measures that camera on both targets, with the basin mirror submitted in both timing runs and foliage drawn into it in the enabled run.

- 2026-12-05 Design review at `5d4b603d8d4c`, Must Fix 1. Geometry and cutouts share the same build and plantings. The design and WP1.3 now require each accepted fixed and realtime take to identify the crown representation its prepared scene rendered. The checker rejects a missing receipt, a missing representation or a difference from that target’s selected timing arm.

- 2026-12-05 WP1.1 and WP1.2 builder pass. Restored the approved close spruce and shoulder fir at
  the two existing planted roots. Reframed the end of the walk so the fir stays visible during
  the hold. Inspected fixed and elapsed T2 in still air and crosswind on both named targets.
  Root, bough and ground-shadow variation are recorded separately. WP1.3 still needs the
  reserved capture-off measurement. [Target inspection and receipts](../../../.orchestrate/evidence/VEGETATION/WP1/production-stand-6b7202ffc/inspection.md)

- 2026-12-06. The quiet capture-off comparison on `6b7202ffc` matched all eight visual receipts.
  The cutout arm covered 1.024× geometry on M3 Max Metal and 1.025× on hardware Chrome WebGPU.
  Median cutout GPU frame spans were 30.30 ms and 29.00 ms, within the 33.33 ms limit on both targets.
  [Timing record](../../../.orchestrate/evidence/VEGETATION/WP1/production-stand-6b7202ffc/stand.json)
  · [Checker output](../../../.orchestrate/evidence/VEGETATION/WP1/production-stand-6b7202ffc/quiet-stand-check.log)

- 2026-12-06. The integrated build at `9130c91bc` uses the fitted Sun callback for plants and skins
  and preserves the cooked detail-material path. Both visual inspections passed again. The quiet retake
  matched all eight new receipts and measured cutout GPU frame spans of 21.72 ms on Metal and 21.89 ms
  on Chrome WebGPU, with the same projected coverage ratios.
  [Target inspection](../../../.orchestrate/evidence/VEGETATION/WP1/production-stand/inspection.md)
  · [Timing record](../../../.orchestrate/evidence/VEGETATION/WP1/production-stand/stand.json)

- 2026-12-06 WP1 now depends on FOREST-ASSETS WP5 for the shoulder fir. WP3 can land the receipt and timing repairs from the retained builder branch before the new stand is ready. [Builder handoff](../../../.orchestrate/evidence/VEGETATION/WP1-handoff.md)

- 2026-12-07 WP3.1. Ported the complete Sun timestamp and distinct wind receipt guards without the grove trials.
  The device-free regression passed on the Mac Metal host. Replay of the original Metal and hardware Chrome fixtures
  reproduced both timing reports and refused absent or null timestamps and substituted fixed or realtime takes.
  This is historical replay, not qualification of a new stand or new performance evidence.
  [WP3 proof](../../../.orchestrate/evidence/VEGETATION/WP3/proof.md)

- 2026-12-07 WP1 builder pass on all three items. WP1.1 and WP1.2 keep the target inspection at revision
  `2ee115d83`, before the rebase onto main as `a01802f0b` (the WP4 close spruce and the WP5 shoulder fir from the
  version-2 pins, two close spruce companions). WP1.3: ran each target's geometry, cutout and off arms in its own
  foreground quiet window, on that revision and the binaries that rendered the eight visual takes. The checker passes:
  cutout whole-frame medians 29.88 ms on Metal and 31.49 ms on Chrome, against 4.42 ms and 4.59 ms with vegetation off.
  Cutout covered 1.017× geometry on both targets. Fourteen mutated copies of the record were each refused.
  Probably true, not shown: Chrome's 38–42 host load (work that began before the quiet window) did not skew its GPU
  spans, which track Metal's within 5 %. [Inspection and timing](../../../.orchestrate/evidence/VEGETATION/WP1/production-stand/inspection.md)

- 2026-12-09 WP2 builder pass on all seven items at revision `32f224c3c` using the pinned FOREST-ASSETS WP2 family.
  Added deterministic placement derivation, dynamic `FoliageWind`, wind-expanded bounds, per-view LOD with hysteresis,
  relightable octahedral impostors (forward, mirror, Sun caster), C07 invalidation, and secondary-view foliage in `thrum-asset-gpu`.
  Verified WP2.1–WP2.2 on Mac Metal and hardware Chrome WebGPU, WP2.3–WP2.6 CPU and audit proofs, and WP2.7
  `check_canopy_cost.py ridge` (Metal medians `7.94–30.96 ms`, Chrome `3.93–23.99 ms`, `26.76 MB` atlases).
  [Visual inspection](../../../.orchestrate/evidence/VEGETATION/WP2/inspection.md) ·
  [Ridge timing record](../../../.orchestrate/evidence/VEGETATION/WP2/ridge.json)

- 2026-12-10 WP2 rebuild after review FAIL: per-cascade Sun casters (geometry casts where the crown spans one view
  tile of the layer, the paired impostor below) and a stand handoff at the view tile (290/240/200 px). Revision
  `18aa045f9`: Mac enabled/off medians 29.10/7.15 inside-stand, 49.18/16.99 crossover, 45.58/17.04 grazing,
  38.14/23.04 basin ms; Chrome 27.72/5.83, 32.41/6.09, 28.84/5.70, 14.75/8.32 ms; checker exits 0. Basin mirror
  slot 0 at 1.44 m on both targets. [Inspection](../../../.orchestrate/evidence/VEGETATION/WP2/inspection.md) ·
  [Ridge cost](../../../.orchestrate/evidence/VEGETATION/WP2/wp2-7-ridge-cost.md) ·
  [Ridge record](../../../.orchestrate/evidence/VEGETATION/WP2/ridge.json)
- 2026-12-10 Planner, unblocking SHOWCASE WP15 (`needs_dependency`): added WP4, the continuous forest floor: cover derived for the cells round the eye from the world seed, thinned one plant at a time by a stable rank, with the scene choosing the mix for each ground class. WP2's stored ferns stay. Depends on FOREST-ASSETS WP7 and TERRAIN WP3.
- 2026-12-13 Planner, round two of the code review of 12 December (owner, as the lead gave it: "The owner wants the fixes from the code review planned."; "work packages that fix the must-fix tier, in the modules that own the code, placed ahead of those modules' unfinished feature work"). Added WP5 ahead of WP4 for AS1-1, the module's one must-fix finding; PERF2-2 and AS2-5 are the same finding filed twice more. Read against main at `a24cb27b9`: the stage paths are unchanged since `038917660`. The review's second reader corrected the finding: the 8,441 cover plants have no detail band and take no per-plant work, the load is the far crowns and the banded trees, and the cost is an estimate. So WP5 counts first, fixes the fixed waste on the CPU, and leaves selection on the GPU unplanned until a record asks for it. No medium finding shares the fix. The comparison with the last comparable record that SC3-4 asks of `check_canopy_cost.py` stays in the medium round, as Track 12 says.
- 2026-12-13 Owner (planner task) “Plan the work that makes both gaps hold for externally supplied glTF plants and rocks, keeping the current inputs working.” “Don't place this ahead of round one's guardrail work packages, or of the valley's first ground capture (GAME-SDK).”
  WP6–8 follow WP5, round one and GAME-SDK WP64. Asked about the vertex stream and bake in the valley handoff.
  CONTENT-LOOP supplies the cooked attributes and COOKED-DRAW the common evaluator. Link their deliveries before releasing WP7–8. GAME-SDK owns external catalog use.
- 2026-12-13 Owner via valley handoff, “Leaves must be smoothly lit, and keep moving, from either side.”
  WP9 repairs WP1’s forward lighting exclusion after round one. The reported Metal reduction at e38ae2821 is diagnostic only.
  Existing WP6–8 and CONTENT-LOOP WP20–22 cover wind and tangents. WP10 requests separate cooked vertex colour and waits for that provider.
- 2026-12-13 Owner via valley handoff. WP11 follows WP9 behind track 12 round one and precedes unstarted features.
  The near-plane selection gap is independent of backface lighting. Generated CPU controls cover geometry and Sun cost.
- 2026-12-14 River Bend handoff. WP12 joins WP9 and WP11 after round one to repair material promotion.
  WP13 follows the WP5 staging repair before other features. Instance colour spans geometry and impostors independently of WP10.
- 2026-12-14 Design review at `0f55600de0fc`, Must Fix 1. WP12.1 now checks two points in one triangle
  against the rigid draw in both views. Passing the planting root throughout would miss the height split.
  WP12.2 and WP12.3 inspect the same split on solid and cutout cards on Mac and Chrome.
- 2026-12-14 Owner via valley handoff. “Outcome: detail relief that works in batches, or a refusal at setup that names the binding. Never silent residency.”
  WP14 chooses setup refusal after WP12. “Put item 1 ahead of other unstarted feature work, behind round one.”
- 2026-12-14 Owner via valley handoff. “Outcome: spatial or incremental admission, so a game can keep off-trail near detail without visiting the whole stand every frame.”
  WP5 includes moving admission and generated forest costs. “The measurements were taken under concurrent load and are diagnostic.”
- 2026-12-14 Valley handoff. “Facing the sun should reveal coloured light filtered through a blade and less through its veins. A cloud or branch shadow should reduce it. Walking around the same shoot should still reveal a shaded face. Bark and stone should stay opaque.”
  “Please keep an eye on native and browser cost and give us a supported way to verify that the material is in use.”
  WP15 follows WP13 with an optional foliage texture and submitted diagnostics. Existing cooked factors and Sun inputs stay unchanged.

- 2026-12-14 User via the lead, “Small repeated objects must stay on the ground across banks and page seams.” “The game and its art keep their owners.”
  WP16–18 cover the public trial, shared placement and two-target proof after the earlier valley features. [Order and owners](../ARCHITECTURE.md#ground-contact-for-shared-instances).

- 2026-12-14 Owner priority via the lead: “foliage visibly changes as the player moves. Grass appears in front of the player, and whole plants switch off, and the developer judged the image below a high-end game. Keep the existing shading work (WP9 and others) as planned.” “Outcome: an ordinary game built on the SDK keeps a stable plant stand on Chrome and Metal while the player walks. Plants don't appear or vanish visibly through detail changes, culling or a change of internal resolution (dynamic render scale), and transitions are continuous within a real frame budget. Today a detail band chooses by render extent, so a tuft about 7 internal pixels high drops out, and at half scale that happens at about 4 m.”
  Isolated four engine causes in `thrum-asset-gpu`: `projected_height_px` coupled to `render_extent` and jittered `view_proj` (and scaled mirror viewports), frustum culling on jittered `view_proj` with unrotated `1.0x` impostor boxes and one-frame frustum hysteresis loss, one-frame Boolean outer switches on unpaired `FoliageDetailBand`s, and unblended tier overlaps (`Full`/`Reduced` and `Geometry`/`Impostor`, including fine-cascade double casting). Added WP19 and WP20 immediately after WP11 behind round one, ahead of WP12, WP14, WP5 and unstarted features, leaving WP9 and all existing shading and feature items unchanged.

- 2026-12-14 Design review at `13ca26bf13d5`, Must Fix 1. Replaced WP19's per-frame `unjittered ∪ jittered` frustum union (which still oscillated across Halton jitter phases and shifted staged counts across `RenderScale` inside the sub-pixel jitter strip outside unjittered NDC `±1`) with one deterministic, phase- and `RenderScale`-independent padded clip volume derived from `unjittered_view_proj` alone (`(pad_x, pad_y) = (1 / 160, 1 / 90)` covering the 32-phase Halton shift down to the `160×90` internal floor, widening to `1 / current_extent` only on smaller diagnostic targets), updated `WP19.1` and `WP19.2` to assert and ask for phase- and scale-invariant side-plane culling, and took Suggestions 1–3: keeping `DetailThresholds` and `FoliageDetailBand` struct literals intact via additive overrides on `MeshPlacement` / `CookedConfig`, evaluating `proj_px` once per `(plant.id, view)` from a canonical crown reference in the `bind`-time tier index, and recording `WP20`'s `before` takes against the pre-WP19 revision with reflected basin plants clear of `WATERS`'s `0.13%` `858×482` mirror-aspect border.

- 2026-12-15 User via the lead: “3. Dappled sunlight under a canopy stays continuous as the player moves a few centimetres in either direction; today it switches in a 5.98 cm step, with caster counts changing.” “The owner wants convincing free exploration in every direction, judged against shipped high-end games, with motion quality first. Keep the existing work's priorities.” “Prove each outcome on Thrum-owned scenes on Metal and Chrome.”
  Isolated the two causes in `crates/thrum-asset-gpu`: `projected_height_px` evaluated planar depth `clip.w = (view_proj * pivot).w` rather than 3D radial distance `|world_pivot - eye|` (returning `INFINITY` behind `clip.w <= 0.05` where `FoliageDetailBand::admits` rejected `INFINITY < INFINITY`, dropping close off-camera canopy trees across an infinite lateral plane in 5.98 cm while falsely inflating distant lateral trees near `clip.w ≈ 0`), and off-camera Sun-only casters had no persistent hysteresis. Planned WP21 ([design](DESIGN.md#canopy-shadow-continuity-across-small-steps-and-turns-wp21)) immediately after WP11 and ahead of WP19 behind round one, and aligned unstarted WP11 and WP19 with 3D radial distance `|world_pivot - eye|`.

- 2026-12-19 WP9 built. The shared forward material now lifts a smooth normal behind V on either face of a two-sided material, not only on front faces of one-sided ones (`material_lighting.wgsl`).
  Verified: the cooked-view device suite's generated 361-pose orbit holds both foliage draws to their rigid front and rear controls on Metal (largest level difference 0, about 1,100 negative-cosine samples a face, case 4.6 s warm); the old guard and a sign flip are refused; four CPU trace guards run in `./dev check`; capture-off cost stays inside the tripwire on Mac and Chrome (Chrome cutout 24.05 → 23.86 ms, geometry 56.82 → 56.95 ms, under load).
  Verified by builder inspection on both targets: no black bands or flashes through the walking turns, upward pass and white orbit; sprays move while trunks hold. Probably true, not verified: the whole stand remains short of the Mount Shann bar for reasons outside this repair (transmission, colour variation, content). Notes in `.orchestrate/evidence/VEGETATION/WP9/inspection.md`.

- 2026-12-20 WP11 built. A banded plant whose pivot is inside the finite near guard (`clip.w <= 0.05`) now keeps Full geometry alone while its wind-padded box, or a placement envelope without a tight box, meets the view's actual clip planes; invalid projections are refused by every band and the impostor. Main and reflected selection and the Sun-pass run choice moved into `draw/foliage/select.rs`, which staging calls and the tests exercise.
  Verified: the generated stem-and-two-leaf plant stays one Full instance through pivot depths 0.07 to −0.06 m in main and reflected walks, cold or retained, with no Reduced or impostor copy, and is released past its bound; rear plants and guard-depth sentinels gain nothing even with culling bypassed; the restored plant adds 72 B and +3 triangles to a reaching fine Sun layer and an accepting reflected pass, 0 elsewhere. The old behaviour and a global-infinity mutation each fail the tests. Notes in `.orchestrate/evidence/VEGETATION/WP11/proof.md`.
  Probably true, not verified in a running game: the valley brushing-past dropout this repairs; WP21's radial distance will replace the planar guard test, and these fixtures already place neighbours outside the Full radial distance.

- 2026-12-20 WP21 built. Foliage detail bands and crown impostors size plants by radial distance `|pivot - eye|` and the unjittered vertical focal scale (`RadialView`, `foliage/lod.rs`); pivots within 5 cm of the eye are admitted only to Full, invalid inputs nowhere. `PlantHistory` keeps band hysteresis for Sun-only casters as well as drawn plants, committed in `submitted()`. The main camera's own Sun cascades now skip a staged foliage caster whose box, extruded away from the Sun, cannot reach the camera's receivers (`SunCasterVolume`, as skinned casters already did). Staged counts are unchanged. The canopy proving ground is the seeded WP2 stand (`canopy-<pose>` and the `canopy` routes).
  Verified: seven CPU guards (`foliage_radial_canopy_casters`) and the extended Metal case (section D of `cooked_view_gpu::foliage_casters`); the pre-WP21 selection fails that case ("the tree stopped casting"). On the T2 canopy takes, Mac and Chrome: the pre-fix build brightens the lower floor by 10.8 grey levels at a 6 cm step and swings 989–1129 casters through a look-around. The fix holds every pose within 0.18 levels, one caster count, and a constant 1053 casters through the look. Capture-off look-around cost: Mac whole frame 13.5 → 17.4 ms, Chrome 21.4 → 19.5 ms; base-pose hold Mac 12.9 → 16.8 ms, Chrome 11.2 → 14.0 ms. The rise comes from trees behind the camera plane, which the pre-fix build never let cast. Before the receiver filter, the Mac look-around was 23.8 ms, over the tripwire. Mac per-pass Sun readings overlap other passes (docs/CAPTURE.md), so the Mac tripwire reads the whole frame. Notes in `.orchestrate/evidence/VEGETATION/WP21/` (inspection.md, ask.md, record.json, cost.json).
  Probably true, not verified: the valley's own canopy shows the same continuity; the canopy floor still falls short of the Mount Shann bar for reasons outside this repair (soft, coarse dapples, a tiled ground material, no litter).

- 2026-12-20 WP19 built. Every foliage tier of a plant ID reads one canonical projected height per view, from the unjittered view at a 720 px reference times the foliage-detail knob (`TierIndex`, `foliage/tiers.rs`); culling uses one padded unjittered volume. Adjacent tiers hold contiguous cumulative intervals of `[0, 1)` and discard by one steady screen-pixel test (`plant_dissolve.wgsl`, applied in the scene shader behind the `scene_plant_dissolve` override); a terminal tier sinks into its root below an ID-dispersed cutoff, and sink and hysteresis history commit only in `submitted()`.
  Verified: 16 CPU guards (`foliage_scale_stability`) across 3 extents, 5 render scales, mirrors to 160x90 and 32 Halton phases; the extended Metal case (`tier_dissolve.rs` inside `cooked_view_gpu::foliage_casters`, no new device entry): main and mirror pairs read Full fractions 0/.25/.50/.75/1 with constant interior and unchanged shadow, coarse Sun layers fall to the impostor (4 + 5 = 9 passes), the tuft's covered pixels and shadow sink to zero, and C07 is invalid only on arrival. Notes in `.orchestrate/evidence/VEGETATION/WP19/` (verify.py, ask.md, device.log).
  Probably true, not verified: the valley's stands look continuous through governor steps in a running game; the extended Metal case now takes about 40 s alone, close to its 60 s limit on a busy Mac.

- 2026-12-20 WP20 built. The bank walk proving ground (`examples/v1-game/src/vegetation/walk.rs`, `scripts/prove_vegetation_walk.py`) runs one walk and turn before (pre-WP19 `thrum-asset-gpu` plus `scripts/prove_vegetation_walk.before.patch` counters) and after, at 100%, held 50% and stepped 100→67→50→100%, on Mac Metal and Chrome WebGPU. Plants clear the 858x482 mirror-aspect border by their exact placed culling boxes. A Sun double-cast audit and a whole-drop counter are staged per batch.
  Verified at `08997e31a` (`.orchestrate/evidence/VEGETATION/WP20/verify.py` over record.json): after, both targets stage identical main, Sun and mirror counts across 100/67/50 at four poses and across every step hold, with zero whole drops and zero double casts in every frame. Before keeps 55 of 199 start tufts and 30 of 198 bank tufts at 50%, makes 14–317 whole drops per walk and 26–60 double casts per frame. The builder's inspection passes WP20.2 and WP20.3 for continuity and records the density and material gap to the bar (inspection.md).
  Verified, cost (`cost.json`, capture-off, host load 6–40, each reading the lowest of 2–4 repeats): the canopy collapse tripwire holds on matched runs on both targets. After half against after native, the same 761 staged instances: Mac whole frame 25.8 → 23.5 ms, CPU render 10.7 → 16.8 ms (limit 17.1); Chrome whole frame 25.6 → 24.0 ms, Sun 6.4 → 5.4 ms. Before against after at native: Mac whole frame 21.3 → 25.8 ms, Chrome 21.2 → 25.6 ms; Chrome Sun 2.09 → 1.97 µs per caster. After stages 761 instances (483 terminal-fading) and 3,253 Sun casters; before stages 333/1,722 at native and 91/589 at half. The before half arm is the dropout under test, so its pair is recorded and not gated. Earlier this session the tripwire was applied to that unmatched pair, and it failed there (Chrome half whole frame 14.6 → 24.0 ms).
  Probably true, not verified: Mac CPU render swings about 2× with host load in either direction (a profiled pair at load 60 read 66.8 ms native against 33.3 ms half). Most of its non-wait time is `queue.write_buffer` creating a fresh Metal staging buffer per non-empty foliage batch through IOKit, an upload pattern older than WP19; a pooled upload would remove it.

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). D4 → WP22. Headings only. WP20 keeps its place and items.

- 2026-12-20 WP20.1 review fix at `8e2ae9deb`. The original Chrome cost record omitted CPU time. The proving page now exports CPU render time including staging, as on Mac. A missing timed sample fails collection. The verifier checks the repeats and the CPU tripwire on both targets.
  Verified under load in two Chrome runs per arm, with the same forest publication and pre-WP19 control as the walk. All 1,226 timed frames have CPU readings. The lower repeat medians were 9.8 → 11.0 ms at native and 9.5 → 10.9 ms at half. The after GPU span was 23.33 ms native and 19.33 ms half. Both matched comparisons passed. See `.orchestrate/evidence/VEGETATION/WP20/cost.json` and `repeat-{1,2}/`. The Mac costs and reviewed walks are unchanged. CPU render includes other render work, so it does not isolate the cost of staging.

- 2026-12-21 WP20.1 round-2 review fix at `72acf6cc9`. The Chrome capture-off walk previously read the bounded 600-sample report at the end of the 25 s walk, truncating timings at submission 599 before the turn and return. Added `BrowserGame::drain_cost_frames` (`examples/v1-game/src/browser.rs`) and updated the capture-off `vegetation_walk` loop in `examples/v1-game/web/capture.mjs` to copy and release completed timings each animation frame while recording each submission's route time, leaving `haze_cost()` and all other timing consumers unchanged. Extended `scripts/prove_vegetation_walk.py` (`coverage`) and `.orchestrate/evidence/VEGETATION/WP20/verify.py` to require full-route coverage (approach, both turns, holds, return, final hold, mirror on and off), required step-hold scale windows, recomputed medians and rejection of incomplete reports.
  Verified at `72acf6cc9` on paired capture-off full-walk repeats (`full-walk/repeat-{1,2}/`, same cooked publication `6bf1be47…` and pre-WP19 control): all 8 Mac Metal takes cover 99.3–99.8% of route submissions (222–568 timed frames, 0.00–24.91 s) and all 8 Chrome WebGPU takes cover 100.0% (847–1,457 timed frames, 0.01–25.01 s), with zero coverage gaps and balanced mirror-on/off frames. Lower-of-2 medians under load pass every matched tripwire: Mac Metal GPU 24.46 → 29.73 ms native (23.35 ms half), CPU 27.31 → 21.40 ms native (20.02 ms half); Chrome WebGPU GPU 19.79 → 26.74 ms native (19.73 ms half), Sun 3.21 → 4.78 ms native (5.05 ms half), opaque 11.80 → 14.75 ms native (11.08 ms half), CPU 3.40 → 4.80 ms native (4.30 ms half). `verify.py` passes and rejects all 64 incomplete-report controls (all 8 reviewed `8e2ae9deb` truncated Chrome reports plus early-cutoff, 600-frame, no-return and no-final-hold cuts of the new reports). Rendering is unchanged, so the reviewed WP20.2 and WP20.3 visual takes at `08997e31a` are retained. `./dev check` passes on `72acf6cc9`.
