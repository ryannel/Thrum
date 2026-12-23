# PLATFORM-RUNTIME-MAC log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/PLATFORM-RUNTIME-MAC/LOG.md`).

- 2026-12-19 WP19 builder, after the lead cleared the owner's Finder and Problem Reporter windows from Thrum Shared
  Display. Verified: WP19.1 and WP19.2's full check (`pointer`, `native`, `match`) pass via the script's items-only
  check on clean 822915fe4. The pointer was back on the built-in screen 0.228 s after the move, the guard used
  0.03 s CPU a minute, front app unchanged, no new display creation. The arm now compares the put-back pointer
  within one point, because a warp lands on whole points, and retakes the front app when the panel slept at the
  start. Not verified: a live Screen Sharing session. [Evidence](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP19/README.md)
- 2026-12-19 WP19 builder, after the failed review (the guard went blind after its own placement). A process that has
  configured a display keeps reading its own placement, so the guard now places only from a short-lived child, and
  newer code replaces an older running guard. The new faked case and the live `pointer` arm on 4a6713c9b pass. Not
  verified: Screen Sharing, an external display, the cause inside CoreGraphics.
  [Full entry](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/log-entries.md#entry-3) ·
  [evidence](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP19/README.md)
- 2026-12-19 WP19 builder, after the second review (a guard whose checkout is removed could not place). The
  placement child now runs the guard's loaded source from `/`, not the checkout's file. Version 3 replaces running
  version-2 guards. Verified: a new faked case (guard's checkout deleted, two re-placements) fails on the reviewed
  code and passes now. Live, a guard started from a copy that was then deleted placed the display back from the
  right and bottom edges (0.98 s, 5.36 s). The item check passed on 7486ec623 with that same guard running. Not
  verified: Screen Sharing, an external display. [Evidence](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP19/README.md)
- 2026-12-19 WP19 builder. The script's check on main failed once on the new checkout-removed case: a race in the
  test, which edited the faked world on the child's `place` event before the child had written it. The case and
  part (7)'s case now wait for the guard's own record. Verified: 12 runs in a row, three runs at once, the whole
  test file, and the item check on 8287e494e (both items pass, live arms included).
  [Evidence](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP19/README.md)
- 2026-12-23 Planner, at the lead's request: added WP23, a game's window keeps its frame rate on a busy Mac. No Must Fix was
  open. River Gun's report holds, and planning reproduced the fault and its cure outside Thrum. **Size:** small, one builder
  session and one review, waiting for no other package. **River Bend:** not needed for the release target, measured on a
  quiet Mac, nor for Chrome; its Mac window would stall on a busy one. Swap it in only if the native walk is judged or
  shown on a busy Mac. `NORTH-STAR.md` is unchanged. Done packages in the plan file shrank to a heading and a link.
  [Measurements, size and the swap](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP23-planning/README.md)

<!-- Historical log anchors (full history in Git) -->
<a id="refreshes-lost-with-clouds-absent-in-clouds-wp20"></a>
