# PLATFORM-RUNTIME-MAC plan

Qualifies the Mac frame runtime on the M3 Max and its built-in 120 Hz display (gate G3b). [Design](DESIGN.md), under
[the shared platform runtime](../../design/modules/PLATFORM-RUNTIME.md#g3b-world-and-presentation-lifecycle--selected-partial-implementation)
and [the bounded frame host](../../design/decisions/V1-BOUNDED-FRAME-HOST.md) · [done-when file](DONE.json) ·
[log](LOG.md) · [module list](../ARCHITECTURE.md) · siblings [iOS](../PLATFORM-RUNTIME-IOS/PLAN.md) and
[web](../PLATFORM-RUNTIME-WEB/PLAN.md)

## Open for the owner
- Assumption: the OS-reported presented time of each game drawable is an acceptable witness for built-in
  ProMotion cadence, in place of the Instruments display-swap table, which is empty on this Mac.
- Assumption: a virtual-display lease lasts 30 minutes unless its caller names a limit, at most two hours and
  only while the lease holds no display-sleep assertion. The owner gave no number.
- Assumption: "the launching run is gone" means any ancestor of the launcher at lease start has exited.
- Assumption: once a run has needed a window, the shared display stays in the display arrangement until logout
  or restart, because a boot may create it only a few times. On 18 December the owner lost their pointer on it
  and asked whether it is needed: it stays only if WP18's record says `keep`, with WP19 keeping the pointer off it.
- Assumption: the display creation budget is five a boot. The owner gave no number.
- Assumption: a checkout from before WP10 is stopped by an audit the lead runs, not by the tools refusing it,
  and display records made before WP10 stay, because both would need root. The load gate is the backstop.
- Assumption: four runs hold the shared display at once, and a fifth waits up to five minutes before it is
  deferred. The owner gave no number.
- Assumption: the V1 showcase game's next gate run, not WP10, is its first live window on the shared display.
- Assumption: a lease keeps its own bounded display-sleep hold and wakes a sleeping panel once as it starts,
  because a leased window presents nothing once the panel sleeps (WP9). "Unattended work never holds the panel
  awake" is read as "never outside a lease, and never past its limit".
- Assumption: "when the lead or owner really means it" means a session the orchestrate script did not start. A
  builder or reviewer uses the panel only inside a sitting grant, and otherwise ends `BLOCKED needs_access`.
- Assumption: a sitting lasts 30 minutes unless its opener names a limit, and a sitting or a grant lasts two
  hours at most. The owner gave no number.
- Assumption: the panel watch only reports until the lead turns ending on, and then stops the one process
  that owns the hold or the window, nothing else of that run.
- Assumption: WP14 does not rerun the attended commands whose hold it removes; a reviewer reads each change,
  and the command's first run is its module's next sitting.
- Assumption: "full cadence" and "still right" for a covered window mean at least 90% of the built-in screen's
  refresh rate and of a leased window's pacing, the bound WP9's measurement used. The owner gave no number.
- Assumption: WP18 measures a window covered or ordered behind on the Space the owner is on. Another Space,
  native full screen and Mission Control are not measured: producing them would take over the owner's screen.
- Assumption: a pointer that reaches the shared display is back on the owner's screen within one second, and
  WP19's live proof may move the owner's pointer once, for about a second, and put it back.

## WP0 The Mac qualification plan passes independent review: done
[record and review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP0-M1-records.md#m0-reviewed-mac-qualification-plan-done)

## WP1 The same Mac game resumes after graphics loss: done
[record and review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP0-M1-records.md#m1-the-same-mac-game-resumes-after-graphics-loss-done)

## WP2 The cooked valley presents smoothly on built-in ProMotion: done
[record and review](../../../.orchestrate/evidence/render/mac-m2-20261113/README.md)

## WP3 After the Apple tile change, the cooked valley still moves and presents smoothly on built-in ProMotion: done
[design](DESIGN.md#wp2-and-wp3-qualification-protocol)

## WP4 The running world commits a tick while its Metal device is unavailable on a busy Mac: done
[design](DESIGN.md#running-world-recovery-under-load-wp4)

## WP5 The Mac window admits numbered frames while completed renders await timing readback: done
[design](DESIGN.md#numbered-admission-in-the-ordinary-mac-window-wp5)

## WP7 Unattended Mac window launches and checks succeed while Screen Sharing is connected: done
[design](DESIGN.md#virtual-display-leases-under-screen-sharing-wp7), whose slot lock WP10 replaces

## WP6 Builders can run Thrum on a chosen display while the owner works: done
[design](DESIGN.md#background-windows-for-automated-runs-wp6), whose display per run WP10 replaces

## WP10 Every background window shares one virtual display, however many runs use it at once: done
[review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP10-review.md)

## WP11 A boot makes the shared display only a few times, and the tools refuse before the Mac can wedge: done
[design](DESIGN.md#a-display-kept-for-the-boot-and-a-creation-budget-wp11)

## WP12 A display host that fails says why and spends no second creation, and an old host cannot keep a looser budget: done
[design](DESIGN.md#every-way-to-spend-a-creation-is-counted-and-a-failure-is-reported-once-wp12)

## WP9 A background window never outlives its run or keeps the display awake: done
[design](DESIGN.md#bounded-leases-and-a-display-that-can-sleep-wp9)

## WP17 Mac power and process checks still find the right records when another app emits invalid UTF-8: done
[design](DESIGN.md#reading-mac-system-reports-wp17)

## WP18 A record shows whether a game window behind the owner's windows still presents and measures as a leased one does

Build [the measurement](DESIGN.md#whether-the-shared-display-is-needed-and-the-owners-pointer-wp18-and-wp19) as
an arm of `scripts/check_background_windows.py` and take it once, under the `gpu` lock. WP6's focus check has
the cover window and the observer, and WP9's measurement the counters and the capture. Take it before WP13 merges, because WP13's decision refuses
the built-in arms' windows; if it has merged, end `BLOCKED` saying so. Either outcome finishes this work
package. End your report with the outcome on its own line.

## WP19 The owner's pointer stays on their own screens while leased runs go on

Read WP18's record first. These items are written for `keep`. When the record says `behind`, build nothing and
end `BLOCKED: WP18's outcome is behind; a planner replaces WP19 with the move behind the owner's windows and
the retirement of the shared display`.

For `keep`, build [the pointer guard](DESIGN.md#whether-the-shared-display-is-needed-and-the-owners-pointer-wp18-and-wp19)
as a script of its own; `scripts/display_host.py` stays as it is. The running host is an older checkout's and
holds other builders' leases, so stop nothing. Measure early whether macOS keeps a corner-only arrangement, and
log what it did.

## WP13 A builder's or reviewer's run cannot open a window on the built-in panel unless the lead or owner opened or granted a panel sitting

Build parts 1 and 2 of [the design](DESIGN.md#the-built-in-panel-is-for-panel-sittings-only-wp13-to-wp16):
the sitting's record, limit and ends, the sitting grant, and the one decision in `thrum-app`, `thrum-cli`,
`scripts/background_launch.py`, `scripts/background_launch.mjs` and the Swift helpers.

- `scripts/panel_sitting.py` keeps its panel checks and its exit 75. Its callers in other modules' items
  (`WATERS` WP11.6, `GATE-TIME` WP38.2) keep working as written.
- The `displays` arm of `scripts/check_background_windows.py` selects existing screens from a role run, which
  the decision now refuses. Its item is Done and is not run again; move what it asserted to the faked cases.
- WP13.4 needs a grant. Finish the other three items, then end `BLOCKED needs_access` asking the lead for a
  ten-minute grant. Do not open a window on the built-in panel any other way, in this work package or to debug it.
- The lead's part after the merge is in [the design's checklist](DESIGN.md#the-built-in-panel-is-for-panel-sittings-only-wp13-to-wp16).

## WP14 No script keeps the display awake by itself: a lease or a panel sitting does, and only for its own length

Build part 3 of the design. The places are other modules' check scripts, as WP9's lease sites were; change only
how each wakes and holds the display, and note in the log, for that module's planner, any place whose item
would need new words. The games repository's scripts are in scope: the record lists them and the audit reads
them. Add the display hold only if the sweep finds a place that needs it; the faked cases of WP14.1 stand
either way.

Run each leased, no-hold and display-hold place's command once after changing it. Do not run an attended
place's command, open a sitting or ask for a grant: change only its wake and hold, and record the call by which
it reaches the panel. WP14 never ends `BLOCKED needs_access`.

## WP15 A hold or a window that gets past the rules is found within half a minute, and ended once the lead turns that on

Build part 4 of the design as a process of its own. Do not add it to `scripts/display_host.py` or give it any
connection to the host. The live arm runs in report mode only; end mode is proved by the faked cases, and the
lead turns it on.

## WP16 A builder can compare frame cost without the built-in panel, or knows that the comparison takes a sitting

One measurement, in one sitting the lead grants: [the design](DESIGN.md#the-built-in-panel-is-for-panel-sittings-only-wp13-to-wp16)
gives the routes and the rule. Prepare the build, the route and the three launch commands first, then end
`BLOCKED needs_access` asking for a thirty-minute grant. Take each run once.
