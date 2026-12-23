# PLATFORM-RUNTIME-IOS log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/PLATFORM-RUNTIME-IOS/LOG.md`).

- 2026-11-07 First dev-simulator runs: Rust leaves the iOS main thread unnamed, so the witness asks
  `pthread_main_np`. `thrum-v1://` URLs raise an "Open in" prompt, so route commands moved to Darwin notifications.
  The simulator control tool needs a person's grant, so touch moved to a self-hosted XCUITest runner. All rows then
  passed on the dev device (`tmp/g3b-ios-lifecycle/dev-run7/`). Screens: startup matches the baseline, hidden view
  black, scene back after replacement and resume. The swipe's on-screen movement is not identifiable among 10,000
  grid entities under a fast day cycle; the committed-position witness (seam 2b) carries that row.
- 2026-11-07 Thrum Core approved seam 2 with conditions (answered in *Root conditions*). Added the `sample-actor`
  witness and the `stall-present` raced-present row. Each `simctl spawn` takes about 1.3 s, so waiting to observe a stall
  before posting the revocation spent most of the 5 s window (dev run 8 missed it); the route now posts the revocation
  straight after the stall request and proves it landed inside by the deferred release. Dev run 9
  (`tmp/g3b-ios-lifecycle/dev-run9/`) passed every row: exactly one raced present, swipes moved the committed actor
  9.7 m each, and the held finger's two old-window events moved it 0.000 m.
- 2026-11-07 M1–M3 close review (fresh subagent): M1 PASS. M2 blocked on visible movement (fixed: nudge row with
  cropped captures; `dev-run10` shows the lone square past the grid edge). M3 blocked: a resume during preparation
  left the display link stopped because only `Starting` started it on the prepared reply (fixed). Non-blocking notes
  taken: lock wording, stale-row bracketing logged. Others recorded for follow-up: in-section epoch check as a
  read-modify-write for a formal happens-before on configure; touches on a Busy-released window before
  `finish_release` go uncounted; stale detection keys on touch id; a real UIKit `Cancelled` phase is unit-tested only.
- 2026-11-07 Thrum Core accepted the race witness (exactly one admitted present, detach after release) and the XCUITest
  driver as the real simulator input witness. The `release_surface` and `Take::Busy` comments now describe the
  final-check race. Overloads on fresh runs (`route-fresh-7`: 1 overload, 893 refused ticks; `route-fresh-8`: 3, 799)
  come from host load on the shared Mac starving the simulated world lane. The fixed clock refuses the backlog and
  drains it before resume. The disposition is logged with each run, and these runs make no physical-device timing claim.
  One display-target callback took 1.6 s in `route-fresh-8` outside any stall, also host descheduling; it is reported
  and not gated.

- 2026-11-11 Plan reshaped for orchestrate 1.7.0. `Shell design`, its scope and `Seams for Thrum Core` moved to
  the design. The M1–M7 sections, review answers, root conditions and follow-ups moved to
  [records](../../../.orchestrate/evidence/PLATFORM-RUNTIME-IOS/M1-M7-records.md). M1–M6 were renamed for what someone can see.
  No item or scope changed.
