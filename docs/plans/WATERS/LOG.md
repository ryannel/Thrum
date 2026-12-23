# WATERS log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/WATERS/LOG.md`).

- 20 December 2026. Planner: moved out of PLAN.md, which holds only what is left to build.
  Waterline comparison: in a Metal development run of `crossing.pair.solar` the median height on
  the centreline 7 cm behind the lead transom was 0.77 m below lake level between 5 and 7.5 s. The
  interaction term accounts for nearly all of it, and the hull followed the incident waves.
  WP41: its review passed independently of WP36. Content Loop, Game SDK, Terrain, Vegetation and
  Platform Runtime Web use WP41 as their dependency, and WP37.1 uses the same command line.

- 20 December 2026. WP54: `Fixture::warm_cooked` now draws inside the test kit's
  `wait::until`, ending on `Drawn`, on `Failed` with the content's error, or after 90 s on the
  clock (the value of `thrum_asset_gpu::DRAWN_DEADLINE`, kept as a local constant because
  `water-scene` does not depend on that crate); frame n draws at min(n, 120)/120 s. Verified on
  Metal: the four cases main's `gpu-tests` failed on 19 December pass in the item's check and on
  twenty cold first runs (fresh binary copies), taking 1.2 to 52 s under other builders' load. Probably true, not yet seen: main's hourly check stops
  reporting `cooked island did not draw`.
  [Evidence](../../../.orchestrate/evidence/WATERS/WP54/summary.md)

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  The lead's hold is lifted for WP36, WP53, WP49, WP50 and the new WP55 (the waterline), in that order. WP36's items are unchanged.
  Checked against main: WP53's per-pixel distances and WP49's graded mirrors are built, so both need captures and review. WP50's and
  WP51's mechanisms are built and share one record, so WP51's items join WP50. WP43, WP47 and WP48 are on main with their tests:
  the release has their gain, and their closing proof is later. The plan's water comparisons moved to the design.

- 2026-12-22 The visual battery and an independent reviewer saw glassy hills in the lake during the shower
  at 24–26 s on Metal and Chrome (`proof17`, `e6d6d2f7b`). [WP56](DESIGN.md#wind-on-a-lake-in-rain-wp56)
  admits rain and hollows with live wind, combines the two ambient capabilities and keeps levels, rain and
  wave powers together for drawing and queries. Added cost controls and whole-walk inspections on both targets.
  The owner's battery Codex session builds it after `PUDDLES` WP10, outside the 40 places. Neither the boat
  nor the release waits for it. No existing package or item changed.

- 2026-12-22 Moved the three-speed Metal comparison from the plan to the design. WP31's calm equilibrium
  and CPU swell checks alone missed the loss of keel contact in a 15 m/s head sea. For WP55 the battery
  session landed a narrower river lens and a bed that fades toward the horizon before the waterline retake.

<!-- Historical log anchors (full history in Git) -->
<a id="wp13-approach-decision"></a>
<a id="wp15-diagnosis"></a>
<a id="wp25-workspace-timing"></a>
