# VEGETATION log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/VEGETATION/LOG.md`).

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP4 is dropped by the owner, not started. WP13 and WP15 move ahead of WP23, because the release needs them and WP23 waits.
  WP16 to WP18 are later: River Bend grounds its own litter and passes its check for 1,942 sticks on both targets.
  They keep their items for GAME-SDK WP89.

- 2026-12-22 Planner, revising the design after its review at `62b60b635` (one Must Fix). WP15 built a second leaf-transmission model beside
  `LIGHTING` WP3's closure. Its map, and a crown's own values, now set that closure's amount and colour, and the closure does the lighting.
  A placement's value and a map multiply. The view-angle weight and the direct-Sun-only assumption are gone, and WP15.1, WP15.2, WP15.4 and WP15.5 are rewritten to match.
  Suggestions 1 to 3 taken, and 4 except WP23.1's inline check. [Each point of the finding](../../../.orchestrate/evidence/VEGETATION/design-revision-2026-12-22.md)

- 2026-12-23 Planner task via the lead: "Move WP23 ahead of WP13 in the module's build order, so WP23 is the next work package to build."
  WP23 repairs the one repeatable failure in main's `gpu-tests` check, main can't be green until it lands, and it depends on nothing.
  This replaces 22 December's order for WP23 only. WP13, a release package, follows straight after it, then WP15. No item, check, dependency or design text changed.

- 2026-12-22 — WP23 built. The foliage caster and hooked material GPU checks share hosts, and each reload wait covers one or two cold shader variants. `crates/thrum-asset-gpu/src/draw.rs` compiles the volume pipeline only for a contribution that places a volume.
  - Verified (`.orchestrate/evidence/VEGETATION/WP23/README.md`, `record.json`): caster case 1,892 → 341 pipelines (18%), 111 → 8 hosts; material case 328 → 132 pipelines (40%), 21 → 9 hosts. Independent sections run side by side on their own devices. `./dev gpu-tests` passes them in 8.6 s and 9.0 s at load ~100. Dropping the hook's foliage replacement, or casting only camera-visible plants, fails the matching case.
  - Verified: a promotion does not stall a game. Frames submitted while a hook compiled took 1.16 ms median against 1.45 ms otherwise, and promotion follows validation by a frame. The 12 s failure was four cold shadowed variants in one wait, two for a mirror the check never read.
  - Not covered: removing the wind margin from the culling boxes does not fail the new caster case. I did not run that control on the old one.
  - Probably true, not verified: a foliage-only contribution could skip the hooked rigid variant it never draws.
- 2026-12-23 — WP23 follow-up: WP23.2 timed out in the script's checkout. `material::clock_tests::the_documented_scroll_and_a_legacy_hook_compile_in_every_hooked_variant` used 1.7 s of CPU and took over 10 s at load ~130.
  - It now finds each scene's seam key in one pass, combines each scene once per path instead of three times, and works on four threads: 0.9 s of CPU, 0.6–0.7 s in all. All 24 variants of the 4 classes are still validated.
  - Verified (`.orchestrate/evidence/VEGETATION/WP23/README.md`): the keys of all 1,274 scene sources equal the old extraction's. A missing clock binding, a colliding binding and a WGSL error each still fail it (`clock-mutants.log`).
  - Fixed: WP23 had reserved four nextest threads for its two GPU cases without the matching merge weights, so `scripts/test_merge_verify.py` failed on main.
