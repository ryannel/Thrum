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

- 2026-12-09 WP2 builder pass on all seven items at revision `32f224c3c` using the pinned FOREST-ASSETS WP2 plant
  family (`6bf1be47ae395d3cb0d8b1892c1b1cba42750aba842c3bf51e9c088171ab4551`). Added deterministic seeded placement
  derivation (`derive_placements`), dynamic `FoliageWind`, wind-expanded frustum and caster bounds, per-view projected-size
  LOD selection with hysteresis and bounded overlap, relightable octahedral crown impostors (forward, secondary mirror,
  and Sun caster), per-instance C07 history invalidation, and secondary-view foliage rendering in `thrum-asset-gpu`.
  Verified: WP2.1 (Mac Metal) and WP2.2 (hardware Chrome WebGPU) T2 fixed/realtime bank-to-ridge walks, overlook wind
  reversal + sunset-to-morning relighting, and quiet `12.0 m` basin mirror slot `0` reflecting the off-screen asymmetric
  crown; WP2.3–WP2.6 CPU proofs (`vegetation_canopy::`) and equal-size side/above geometry-vs-impostor audits; WP2.7
  `check_canopy_cost.py ridge` passing on both targets under shared load (Mac Metal medians: `28.54 ms` inside-stand,
  `30.96 ms` crossover, `29.01 ms` grazing-ridge, `7.94 ms` reflected-basin; Chrome WebGPU medians: `3.93 ms`, `23.99 ms`,
  `5.11 ms`, `6.68 ms`; `26.76 MB` resident atlases).
  [Visual inspection](../../../.orchestrate/evidence/VEGETATION/WP2/inspection.md) ·
  [Ridge timing record](../../../.orchestrate/evidence/VEGETATION/WP2/ridge.json)
