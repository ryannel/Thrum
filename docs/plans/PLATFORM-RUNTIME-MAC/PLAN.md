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
- Assumption: once a run has needed a window, the shared display stays beside the owner's screen until logout
  or restart, with no run holding it. The owner asked that a boot create it at most a handful of times; keeping
  it is the only way found, and it means an extra screen in the display arrangement all day.
- Assumption: the display creation budget is five a boot. The owner said "a small per-boot budget" and gave no
  number. Past it every background window is refused until the Mac restarts.
- Assumption: a checkout from before WP10 is stopped by an audit the lead runs before builders start again, not
  by the tools refusing it, because such a checkout shares nothing the tools can reach without root. The load
  gate is the backstop. A checkout with WP10 is refused outright.
- Assumption: four runs hold the shared display at once, each in its own area, and a fifth waits up to five
  minutes for one before it is deferred. The owner gave no number.
- Assumption: display records made before WP10 stay, because removing them needs root.
- Assumption: WP10 does not rerun the V1 showcase game's own window commands (`mac`, `exit`, `frames`) on the
  shared display. It proves that the games repository creates no display and leases through the engine's
  launcher; the game's next gate run is the first live game window on it.

## WP0 The Mac qualification plan passes independent review: done
[record and review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP0-M1-records.md#m0-reviewed-mac-qualification-plan-done)

## WP1 The same Mac game resumes after graphics loss: done
[record and review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP0-M1-records.md#m1-the-same-mac-game-resumes-after-graphics-loss-done)

## WP2 The cooked valley presents smoothly on built-in ProMotion: done
[record and review](../../../.orchestrate/evidence/render/mac-m2-20261113/README.md)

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

## WP7 Unattended Mac window launches and checks succeed while Screen Sharing is connected: done
[design](DESIGN.md#virtual-display-leases-under-screen-sharing-wp7), whose slot lock WP10 replaces

## WP6 Builders can run Thrum on a chosen display while the owner works: done
[design](DESIGN.md#background-windows-for-automated-runs-wp6), whose display per run WP10 replaces

## WP10 Every background window shares one virtual display, however many runs use it at once: done
[review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP10-review.md)

## WP11 A boot makes the shared display only a few times, and the tools refuse before the Mac can wedge

Build [the kept display and the creation budget](DESIGN.md#a-display-kept-for-the-boot-and-a-creation-budget-wp11)
in `scripts/display_host.py`, `scripts/background_launch.py`, `scripts/virtual_display.m` and
`scripts/check_background_windows.py`. This builds first and alone: every other builder is held until it
merges.

- Copy `tmp/display-investigation/colorsync-load.md` from the main checkout
  (`/Users/ryannel/Workspace/thrum`) into this module's evidence folder as `WP11/colorsync-load.md` first; the
  design links it there.
- Order the work so the Mac is never at risk. Do not run `scripts/check_background_windows.py` or open any
  window from a checkout whose host still has the idle exit. The faked cases of WP11.1 pass first, apart from
  case 16, which waits for the tracked readings. Only then take a reading, and only if the gate admits, run
  `kept`, then WP11.3's arms on the host `kept` left running.
- The whole build may create the display three times in one boot at most. Read the boot's count from the
  status report before each live run. If a live run would exceed that, stop and report.
- The live items need a boot in which the gate admits a creation. The boot of 12 December that began at
  05:44 is overloaded and will not. If the gate refuses, record the reading, which is the overloaded row of the
  tracked readings measured for real, and end `BLOCKED: the Mac needs a restart`. Do not kill a process,
  restart a daemon or delete a macOS record.
- The tracked readings come in this order, which spends one creation. Take the reading with no creation yet
  before the boot's first creation. Set a provisional threshold from the investigation's measured rise (about
  2 requests per 5.05 s for each creation). Run one ordinary lease, which creates the display, and take the
  one-creation reading. Derive the threshold from the two tracked readings; only then does WP11.1's case 16
  pass. Run `kept` on the host that lease left running, so it creates nothing.
- If the Mac sleeps (system sleep, not display sleep) during the build, note the host's display ID before and
  after in the proof; the design lists it as not measured.
- If a display-list query takes over 10 seconds at any point, stop creating displays and report the times.
- The games repository needs no change: its scripts lease through this checkout's launcher. The audit reads it.

## WP12 A display host that fails says why and spends no second creation, and an old host cannot keep a looser budget

Build [the design](DESIGN.md#every-way-to-spend-a-creation-is-counted-and-a-failure-is-reported-once-wp12) in
`scripts/display_host.py`, `scripts/background_launch.py`, `scripts/display_audit.py` and
`scripts/test_background_launch.py`. Create no display and open no window: every case is faked, and the host
that is running is left alone. The suite's case that expects a killed host to lead to a second counted
creation describes the behaviour this replaces for the lease that was waiting; a later lease still starts a
new host. The six worktrees the audit names today are the lead's to clear.

## WP9 A background window never outlives its run or keeps the display awake

WP9's code is merged at `5a0f5be26` and its four items passed for the builder before the Mac wedged. After WP11,
what is left is to move the `bounded` arm onto the shared display and prove the items again. The arm runs on the
host that is running and never kills it, stops it or waits for it to exit. Do not repeat the sleep measurement. The design is
[bounded leases and a display that can sleep](DESIGN.md#bounded-leases-and-a-display-that-can-sleep-wp9).

Waits for GAME-SDK WP45: until a repeat `thrum run` compiles nothing, no build before a lease can make the leased
run's build fresh, so WP9.3 cannot pass. The fix for the review's finding is on branch
`build/platform-runtime-mac-04133bc2`, not merged; the
[handoff](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP9-handoff.md) lists what to rerun once WP45 is Done.
