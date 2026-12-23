# CULLING log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/CULLING/LOG.md`).

- 2026-12-02 WP4 uses the TEST-SUPPORT watchdog to await each original field frame and endpoint capture. On the shared
  M3 Max Metal device both release cases retired all 1,930 ticks per mode and matched Direct at all 79 scheduled views.
  Occlusion drew at most half of Frustum on 1,918 mixed-mesh and 1,917 sprite ticks, out of 1,930 paired ticks in each.
  The every-tick option follows the same capture and equality path by inspection, not a separate run. The branch repository
  check passed. [WP4.1 target evidence](../../../.orchestrate/evidence/CULLING/WP4/README.md).

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). D10 → WP5. Headings only.

- 2026-12-20 Planned WP5 against COOKED-DRAW WP10 and the [track 15 observation rules](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages).
  The device records check which mode ran and which instances it rejected because the first WP3
  review found comparisons that ran Direct twice. Tile and plant decisions remain with their owners.

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP6 (the review's item 1) goes ahead of WP5, trial first. WP5 is unchanged and is marked later.

- 2026-12-22 [Design review](../../../.orchestrate/evidence/CULLING/design-review.md) of WP6: changes requested, three Must Fix. All three are settled in the files.
  MF1, outcomes that could not pass: one rule in the design now decides, and WP6.1 to WP6.3 use it. Each of its outcomes passes, WP6.2's
  check guards the edges in all of them, and a gain on either walk or recipe counts.
  MF2, a count that misleads: the fragment count is gone. The paired times decide, and a small scene of overlapping layers with a control shows the cause.
  MF3, the module list: [the ruling on WP6](../ARCHITECTURE.md#ruling-on-culling-wp6) keeps what every opaque entry owes. The replacement is made where
  Metal's shader modules are created, so no module's entry changes. [A probe through `wgpu`](../../../.orchestrate/evidence/CULLING/wp6-replan/results.txt) showed the
  rewrite correcting all 548 edge pixels. Its own layer timings failed their control and are not used.
  All six Suggestions are taken. The older one on WP5's "including overdraw" stays open with WP5, which is after the release.
