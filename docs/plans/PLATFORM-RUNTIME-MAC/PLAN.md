# PLATFORM-RUNTIME-MAC plan

Qualifies the Mac frame runtime on the M3 Max and its built-in 120 Hz display (gate G3b). [Design](DESIGN.md), under
[the shared platform runtime](../../design/modules/PLATFORM-RUNTIME.md#g3b-world-and-presentation-lifecycle--selected-partial-implementation)
and [the bounded frame host](../../design/decisions/V1-BOUNDED-FRAME-HOST.md) · [done-when file](DONE.json) ·
[log](LOG.md) · [module list](../ARCHITECTURE.md) · siblings [iOS](../PLATFORM-RUNTIME-IOS/PLAN.md) and
[web](../PLATFORM-RUNTIME-WEB/PLAN.md)

## Open for the owner
- Assumption: the OS-reported presented time of each game drawable is an acceptable witness for built-in ProMotion
  cadence, in place of the Instruments display-swap table, which is empty on this Mac. It is not the kernel's
  swap record or photons. Overturning it means finding why the display source is silent before WP2 can close.
- Assumption: a virtual-display lease lasts 30 minutes unless its caller names a limit, which may be at most two
  hours, and only while the lease holds no display-sleep assertion. The owner asked for a bounded lifetime and
  gave no number.
- Assumption: "the launching run is gone" means any process that was an ancestor of the launcher when the lease
  began has exited, so a window launched and deliberately detached from its shell ends with that shell.
- Assumption: at most six leases hold a display at once on a Mac, and a seventh is deferred. The owner gave no
  number.
- Assumption: display records made before WP10 stay, because removing them needs root.

## WP0 The Mac qualification plan passes independent review: done
[record and review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP0-M1-records.md#m0-reviewed-mac-qualification-plan-done)

## WP1 The same Mac game resumes after graphics loss: done
[record and review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP0-M1-records.md#m1-the-same-mac-game-resumes-after-graphics-loss-done)

## WP2 The cooked valley presents smoothly on built-in ProMotion

The [13 November current-build proof](../../../.orchestrate/evidence/render/mac-m2-20261113/README.md) supplies fresh motion,
window replacement and matched cadence arms from the merged `7a791b20` source.

Needs `T2-CAPTURE:WP0` only; no item waits on `APPLE-TILE`. Each item's full protocol is in
[the design](DESIGN.md#wp2-and-wp3-qualification-protocol), and the done-when file owns the criteria. Cadence is
judged from the OS-reported presented time of each game drawable, because both 11 November traces had empty
display tables for a cause that is not authorization
([diagnosis](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/m2-display-event-diagnosis.md)).
[The attended runbook](../../../.orchestrate/evidence/render/mac-m2-presented-20261111/RUNBOOK.md) holds the tested collection commands; its
trace steps are replaced by WP2.4 and WP2.5. For the attended items the owner unlocks the Mac and wakes the
built-in panel, and nothing else. Verdicts on `0d53d3aa` qualify only that build
([history](../../../.orchestrate/evidence/render/mac-m2-pan/README.md)).

- [x] WP2.1, unattended: current-build runtime content motion over the two-second 0°–36° noon pan and both
      one-second holds, with denied Screen Recording preflights and console state recorded as a witness only.
- [x] WP2.3, attended setup: the shared T2 tap on the real CAMetalLayer window, with output correspondence,
      lease, replacement, stale-generation refusal and capture-OFF direct-path proofs.
- [x] WP2.4, unattended: one reusable command that turns a trace's `ca-client-presented-handler` rows into
      presented intervals per drawable. On the retained 11 November tables it finds the three known two-refresh
      intervals and joins drawable 545's to the game's own present-call gap. No recording is needed.
- [x] WP2.5, attended setup: a fresh recording of the release game whose retained rows span both `MacM2Whole`
      markers, with every submission joined, the time conversion validated against the markers and the display
      tables' row counts recorded.
- [x] WP2.2, attended setup: after WP2.3, WP2.4 and WP2.5, three matched arms on WP2.1's build, with the normal
      AppKit slider action: capture ON untraced, capture ON traced, capture OFF traced. The OFF arm gives the
      cadence result, with each interval over one refresh period listed and investigated.
- [x] Callback target, opportunity, acquisition and submit, GPU timestamps, engine image time, movie PTS and
      OS-reported presented time recorded as separate measurements, with unmatched samples.

Stop rules:
- Six trace recordings are granted across WP2.5 and WP2.2, each at most 16 seconds with at most 75 seconds of
  finalization, under the `gpu` lock. An WP2.5 recording that meets every OFF-arm condition may serve as that arm.
  When the six are used without both items passing, stop with them open; more recordings need a scoped re-plan.
- A recording that is windowed short of the markers changes the recording configuration, not the witness. Do not
  repeat an unchanged configuration.
- Empty Instruments display tables are recorded and do not block. Do not change Developer mode or any other
  security setting to chase them.
- A locked or sleeping display, an uncovered interval or ambiguous attribution leaves WP2.5 or WP2.2 open. It does
  not block unattended visual work.
- WP2 closes only when all five items pass independent review. WP2.3, WP2.4 and WP2.5 pass before WP2.2's final run.

## WP3 After the Apple tile change, the cooked valley still moves and presents smoothly on built-in ProMotion

Needs `APPLE-TILE:WP3`, and Mac WP2 by module order. It repeats the whole qualification on the changed surface and
present path; [the design](DESIGN.md#wp2-and-wp3-qualification-protocol) has the protocol and the dependency chain.

- [ ] WP3.1, unattended: the complete WP2.1 protocol on the integrated release build, with fresh build, shader,
      content and recipe identity.
- [ ] WP3.2, attended: WP2.3's windowed-tap proofs revalidated, WP2's qualified recording configuration and witness
      command rerun, and all three WP2.2 arms on WP3.1's build.

Stop rules:
- A tooling regression needs a scoped re-plan; this work package grants one recording per traced arm and no
  diagnostic recordings.
- Window logs that only show function cannot pass. Both items need a fresh independent review.

## WP4 The running world commits a tick while its Metal device is unavailable on a busy Mac

Use the TEST-SUPPORT WP7 clock and acknowledgement helpers for the running-world loss interval.
Follow [the running-world recovery protocol](DESIGN.md#running-world-recovery-under-load-wp4) in
`running_world_advances_while_its_destroyed_gpu_is_replaced`. The test-qualified clock entry point on
`GameHost` currently requires macOS and `proving`. The native unit test can also reach the private
threaded-world constructor. Reuse that clock seam while retaining the test's native build coverage.
Run the named case with the main-tier features and shared GPU admission during ordinary builder load.

## WP5 The Mac window admits numbered frames while completed renders await timing readback

Integrate [the numbered window policy](DESIGN.md#numbered-admission-in-the-ordinary-mac-window-wp5)
after APPLE-PRESENTATION WP21. Exercise the actor without a panel sitting. Give SHOWCASE the
release revision and ordinary configuration for WP8.6.

## WP7 Unattended Mac window launches and checks succeed while Screen Sharing is connected

Implement [virtual-display leases under Screen Sharing](DESIGN.md#virtual-display-leases-under-screen-sharing-wp7)
in `scripts/background_launch.py` and `scripts/virtual_display.m` ahead of WP6 so unattended native window
commands and checks run cleanly while `Screen Sharing Virtual Display` is active. Keep WP6's physical-panel
checks unchanged. For WP7.2's live proof script under `.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP7/`, reuse
`session_windowed.build` (`match-proof`) and `scripts/background_windows_observer.swift`.

## WP6 Builders can run Thrum on a chosen display while the owner works

Resume from the [builder handoff](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP6-handoff.md)
at `6daeee81e`. Use the existing background policy and display selector. Repository tools create
one temporary virtual display per unattended native window run and own its cleanup.
The [design](DESIGN.md#background-windows-for-automated-runs-wp6) covers the launchers and failure cases.

- WP6.1 proves two overlapping games stay nonactivating and submit on the virtual display while
  the built-in panel is fully covered.
- WP6.2 exercises the existing name and index selectors, invalid inputs and multi-screen layouts.
- WP6.3 checks the normal launch, restart and capture paths, including SDK input. Physical refresh
  and smoothness sittings still select the built-in panel. Virtual-display timing is simulated.
- WP6.4 covers only the client on the virtual display, then runs the full SESSION match on a fresh
  display and checks both peers' submissions.
- WP6.5 checks cleanup after completion, a game crash and abrupt launcher death, including cleanup
  during a concurrent run. After launcher SIGKILL, the observer must see the run's windows disappear
  before its virtual display does.
- WP6.6 exercises an unavailable private API and verifies that the tool reports the remedy before
  it opens any game window.

## WP10 Background windows run for days of builds without leaving display records that grow on the Mac

Build [reused display identities](DESIGN.md#reused-display-identities-wp10) in `scripts/background_launch.py`
and `scripts/virtual_display.m`, on WP9's merged code. The WP9 builder's
[unproven patch](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP9/identity-slots.patch) shows one way to
hold an identity, and the [probe](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP10/identity-probe.md)
lists what is not yet measured and the WindowServer plist's layout. Time one display query before a live run,
so a wedged Mac is not read as a failure. If WP10.2 finds two arrangements for one set of displays, stop and
report the measurement, because the pool then bounds nothing. Other worktrees lease with the old helper until they take this change.

## WP9 A background window never outlives its run or keeps the display awake

Build [bounded leases and a display that can sleep](DESIGN.md#bounded-leases-and-a-display-that-can-sleep-wp9)
in `scripts/background_launch.py` and `scripts/virtual_display.m`. Take the sleep measurement first, because its
result decides whether the assertion code stays and whether a caller may raise its limit. It is the only item
that needs Screen Sharing disconnected; WP9.2's live proof runs in whichever session the Mac is in. Moving a
caller off-screen changes how another module's proof launches, never what it asserts; a proof you cannot move
without rewording its owner's item stays leased and goes in the log.
