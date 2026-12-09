# Mac frame runtime qualification

9 November 2026. Mac child of the [shared platform runtime design](../../design/modules/PLATFORM-RUNTIME.md#g3b-world-and-presentation-lifecycle--selected-partial-implementation)
and [bounded frame host](../../design/decisions/V1-BOUNDED-FRAME-HOST.md).
[Plan](PLAN.md) · [done when](DONE.json).
This document collects the existing Mac mechanisms and qualification boundaries, including the owner's console
witness correction. Independent review of this consolidated design is owed to the lead/loop.
[The panel policy](#the-built-in-panel-sleeps-unless-a-run-needs-it-wp8) decides when a run may wake the built-in panel.

## Outcome and scope

On the M3 Max with Metal and the built-in 120 Hz ProMotion display, the same cooked valley, world, window and
controls survive graphics loss. A slow noon camera pan retains coherent rock/ridge placement, the authored sphere
sweep and exit, and yaw-consistent settled endpoints. Inspect full-resolution images, native-size crops and motion
at 1× for cuts, snaps, reversals, repeats and local holds. The Ground E view identifies scene and framing. The
work package's worded inspection list and shipped high-end game quality bar govern visual acceptance.

WP0/WP1 retain their accepted plan/recovery evidence. WP2 qualifies the current surface path through elapsed-time
engine motion, real-window tap correspondence and OS-reported presented times for the game's drawables on the
built-in panel. WP3 repeats the
complete qualification after APPLE-TILE WP3 changes the surface/present path. Each result identifies its actual
build, content and recipe. The done-when file owns criteria and proof status.

## Background windows for automated runs (WP6)

`THRUM_BACKGROUND=1` selects unattended launch. Ordinary `thrum run`, playtests and the owner's browser
opener keep their interactive defaults. Set the variable at the automation boundary so direct binaries,
children and watch/restart launches inherit it. In AGENTS.md give builders and reviewers the one-command
form, including ad hoc Cargo runs. Use orchestrate's existing role environment to apply the default to
agent launches in this repository. Standalone check, capture and MCP game entry points apply it themselves
even from a clean owner shell. For unattended native window checks and captures, the outermost repository
tool creates the display and passes its unique name in `THRUM_DISPLAY`. Give ad hoc builder launches the
same repository wrapper. Children, peers and watch restarts share their run's display. Existing offscreen
captures and headless-only commands need no display.

**Temporary virtual display.** The owner's decision on 5 December was “Tools make the hidden screen.”
A short-lived repository test helper probes the private `CGVirtualDisplay` API at runtime and owns one
extended, unmirrored display per run. It needs no installed app, driver, privileged service or owner setup.
Keep its source, binary and private API references out of engine crates, SDK packages, games and exports.
DeskPad demonstrates creating the display, applying a mode and obtaining its native display ID.
[DeskPad display creation](https://github.com/Stengo/DeskPad/blob/main/DeskPad/Frontend/Screen/ScreenViewController.swift)

Before spawning the game, wait for that ID and unique name in the live screen list. Keep the physical
main display and its arrangement in place. Record the created ID and verify each game and controls
window's actual screen against it on first show and after restart. A mismatch fails the proof.
If the private API is absent or macOS refuses display creation/configuration, release any partial
allocation and return a non-passing skipped/deferred result before opening game UI. Name the failed
operation, macOS version and remedy (rerun on a macOS build supporting the helper, or update the
repository helper for this version). A rendering or placement fault on a created display is a failure.

Tie the helper's lifetime to the launcher, including abrupt launcher death, for example through a pipe
whose only writer is the launcher. Drain the run's windowed children before releasing the display so
their windows cannot migrate onto the owner's screen. A supervisor outside a killed process must be
able to reap the run after failure. Confirm removal from the OS display list within a bounded wait.
In the launcher SIGKILL case, an observer outside the run first identifies the live game window on
the run's display. After the kill it verifies that the run's windows are gone across all displays
while the OS still lists that display ID, then verifies that the ID disappears.
Identify resources by run and native ID so cleanup preserves existing screens and concurrent runs.

**Mac window.** Choose the policy before constructing the winit event loop. With the pinned winit 0.30.13,
use the macOS accessory activation policy (no Dock icon) and `with_activate_ignoring_other_apps(false)`.
winit still calls AppKit's activation method at startup. From Sonoma, AppKit ignores that Boolean
and uses launch context to decide the request. WP6.1 observes the outcome throughout the launch.
[Pinned winit startup](https://docs.rs/winit/0.30.13/src/winit/platform_impl/macos/app_state.rs.html#134-137) · [Apple on cooperative activation](https://developer.apple.com/videos/play/wwdc2023/10054/?time=559)
Create the window inactive and hidden, place it, then order it behind ordinary windows through AppKit.
winit's visible inactive creation still calls `orderFront:` and its later `set_visible(true)` makes the
window key. Apply the policy to both `focus_window()` sites in `app.rs`, proof/always-on-top attributes,
fullscreen transitions and cursor grabs. The floating `MacPanel::show(None)` chooses the main screen
and calls `orderFrontRegardless`. Keep it hidden unless a proof exercises the panel, in which case give
it the same placement and ordering as the game. Background runs must never raise a window to obtain
display-link callbacks, switch the owner's Space, or restore focus after briefly stealing it. Keep
engine-only captures on their existing offscreen paths. [AppKit window ordering](https://developer.apple.com/documentation/appkit/nswindow)

For the focus check, start the OS activation observer before the two games and register key-window
notifications before creating their windows. Compare stacking using window numbers and a nonactivating
witness on the virtual display. On the built-in panel, model a fully covered desktop with an opaque,
input-ignoring test window spanning the panel behind the owner's work. Verify coverage from bounds
and window order against a nonactivating physical-panel probe throughout the submission interval.
Leave the owner's windows, keyboard focus, pointer and Space alone. Overlap the games on the
virtual display with drawable area for both and require actual surface submissions from each.

**Proofs that need window submissions.** macOS can suspend presentation when another window fully
covers a game. Place proof windows on the run's virtual display with room for each to draw.
Once ordered, each native window reports its AppKit occlusion state to the launcher,
independently of render callbacks. Admit the measured run when each required window is at least
partly visible. For the Mac-to-Mac windowed match, check both peers before starting play and observe changes
through the measured interval. [AppKit window occlusion](https://developer.apple.com/documentation/appkit/nswindow/occlusionstate-swift.property)

If a required window is fully covered at admission or becomes fully covered during measurement,
end the attempt, clean up its processes and return a nonzero deferred result naming the window,
display and reason. Release the proof's resources, including its virtual display.
A missing window, renderer fault or insufficient submissions on visible windows fails the check.
Only the match validator can publish a passing match record.

WP6.4 exercises the normal Mac-to-Mac match command twice. On the first run's virtual display an
opaque, nonactivating test window covers only the client at launch. Verify the host can draw, the client
defers before play, and both peers exit. Retry from the start on a fresh virtual display with drawable
area for both peers. Retain the match validator's digests and per-peer submission counts.

**Display selection.** In background mode, optional `THRUM_DISPLAY` accepts an exact macOS display name
or a 1-based index into the current `NSScreen.screens` list. Use `localizedName` and the native display
ID together (winit's Mac monitor name is a model number). With no selector, use the primary screen.
Place within the selected screen's visible frame in AppKit points before first show, including on screens
left of or above the primary and at another backing scale. Qualification positions are relative to the
chosen screen. Resolve once per launch, report the actual window screen ID, and on an unknown, ambiguous
or out-of-range selector fail before showing a window and list the available numbers and names. Document
how to see that list and explicitly select an existing screen. The repository wrapper always supplies
the run's selector for its unattended windowed children.

**Launch paths the shell alone cannot cover.**

- Native V1, starter, SDK and windowed match share `thrum-app`. Exercise the normal check/capture wrappers
  as well as direct launches (`game_ui_status.py`, `session_windowed.py`, SDK proof and MCP drivers).
  Retain checks with a real built-in-screen requirement on that screen. Run LaunchServices helper bundles
  in the background, including the capture, cooked-draw, light-list and SDK proof launchers. Forward the
  launch settings explicitly across `open` where the child otherwise gets a different environment.
- Launch unattended Chrome with `--headless=new` and an owned profile. The headed paths are
  `game_sdk_chrome.mjs`, `sdk_outside_chrome.mjs`, `sdk_recording_browser.mjs`, both the JS driver and
  Python-generated opener in `sdk_tools_page*`, the windowed arm in `session_socket_browser.mjs`,
  and `agent_game` in `tools/thrum-cli/src/launch.rs`. Route tools-page opens (including F1) and the
  showcase Chrome opener to an owned headless browser or their existing URL-only path as appropriate.
  Keep the G5 manual interactive browser command explicitly attended. Simulator checks can drive the
  simulated app through simctl/XCTest without bringing Simulator.app onto the Mac desktop.
- The Swift helpers `game_sdk_window` and `sdk_tools_page_key` also activate or AX-raise the target,
  reposition it, or send a system-wide mouse click. Exercise the same game input handlers with
  window-addressed events and the owned browser page with CDP. Check the observed game/tool response,
  including F1 and a click. For pointer lock, check the page's actual acquire/release result. Any proof
  that intrinsically requires foreground system input must explicitly run attended or in an isolated GUI
  session. An unattended invocation must identify that requirement before opening UI and must never
  report such a proof as passed by skipping its assertion.

**Physical-display evidence.** Keep attended built-in ProMotion cadence, fullscreen/Spaces qualification
and 1× panel smoothness sittings explicit in the operator docs. Those invocations deliberately use the
interactive policy, clear the unattended display selector and verify the actual physical display before
recording. WP6.3 exercises the qualification preflight with the built-in ID and with the virtual ID:
only the former is eligible. This check ends before recording. Label virtual-display run records with
the display ID and simulated refresh timing.
A virtual display can prove window placement, rendering and
capture function. A 120 Hz setting on it cannot qualify the built-in panel's refresh or smoothness.

### Virtual-display leases under Screen Sharing (WP7)

While macOS High-Performance Screen Sharing is connected, WindowServer exposes `Screen Sharing Virtual Display`
(`CGDisplayIsBuiltin == 0`) as the active session screen with no built-in physical panel online. In that session
WindowServer exhibits two `CGVirtualDisplay` behaviors:

1. **Single helper-display slot.** WindowServer keeps at most one `T-*` `CGVirtualDisplay` online alongside
   `Screen Sharing Virtual Display`. Allocating a new `CGVirtualDisplay` replaces any previous `T-*` display—reaping
   a helperless display left by an earlier finished run, or evicting another run's still-live `T-*` display if two
   outer leases allocate concurrently (which migrates live windows onto `Screen Sharing Virtual Display` and breaks
   `THRUM_DISPLAY` selection for subsequent children in that run).
2. **Deferred unplug after helper exit.** When the `virtual-display` helper drains its run's child processes and
   windows, releases its `CGVirtualDisplay` reference and exits cleanly, WindowServer keeps that last `T-*` display
   ID listed in `CGGetOnlineDisplayList` and `NSScreen.screens` until the next `CGVirtualDisplay` allocation replaces
   it or Screen Sharing disconnects.

Disconnecting Screen Sharing is forbidden by the owner, and unattended launches and native checks must keep running
while Screen Sharing is connected.

- **Detecting Screen Sharing Virtual Display.** Query the live screen list in a fresh prohibited-activation probe
  (avoiding an in-process cached `NSScreen.screens` view) to determine whether `Screen Sharing Virtual Display` is
  currently online.
- **Cross-worktree single-slot lock under Screen Sharing.** When `Screen Sharing Virtual Display` is active at lease
  entry, outer `virtual_display` leases serialize across processes and worktrees on a per-user kernel advisory file
  lock outside any single checkout (for example in the OS temporary directory). Only the launcher and its
  `virtual-display` helper inherit the open lock descriptor—never launched game children—so that even if the launcher
  receives `SIGKILL`, the kernel holds the slot lock until the helper finishes `drain(owner)` and exits, preventing a
  waiting lease from evicting the display while game windows are still open. Nested calls that already carry
  `display_metadata` (`THRUM_DISPLAY` and `THRUM_VIRTUAL_DISPLAY_ID`) continue to reuse their outer lease without
  re-entering allocation or the lock. When `Screen Sharing Virtual Display` is not active, outer leases do not take
  this single-slot lock, preserving concurrent multi-display runs on local physical displays (`WP6.5`).
- **Replacement without accumulation and truthful teardown.** Under the Screen Sharing slot lock, allocating the next
  run's `CGVirtualDisplay` (`1728×1117` HiDPI or `1280×720` 1×) replaces any lingering helperless `T-*` display left
  behind by the previous exited run; verify once the new screen appears in `NSScreen.screens` that no earlier `T-*`
  display remains piled up alongside the new lease. On teardown, always close the helper pipe and wait for the helper
  to finish draining its process group's windows and exit. A helper timeout, `drained: false` on an established lease,
  or an exit status outside `{0, 75}` raises `RuntimeError` in every session. Poll `online_displays()` for removal of
  `display_id`: when `Screen Sharing Virtual Display` is not active at teardown, keep the 8-second removal deadline
  and raise `RuntimeError` if `display_id` remains online (`"removed": true` on removal); when
  `Screen Sharing Virtual Display` is active and the helper exited cleanly (`0` or `75` with `drained` not false),
  poll briefly for removal and, if WindowServer still lists `display_id`, emit `"removed": false` in the release
  receipt without raising `RuntimeError`, preserving the wrapped command's exit status and `DisplayDeferred` exit
  `75`. Keep `WP6`'s attended physical-panel items and assertions unchanged, and document the Screen Sharing lease
  behavior in `docs/CAPTURE.md`.

## The built-in panel sleeps unless a run needs it (WP8)

The owner, 9 December 2026: “The display never turns off now. It should unlock when needed but it's not good
for it to be on 24/7.” The cause is that every unattended run wakes the display. AGENTS.md tells agents to wake
and hold it for any work that needs the screen. About thirty scripts call `caffeinate -u` or `caffeinate -d`
themselves, the virtual-display lease wakes the display before it allocates
(`scripts/background_launch.py`), and its helper holds a no-display-sleep assertion for the whole lease
(`scripts/virtual_display.m`). None of these was measured to be needed. The power log shows a display wake
about once a second while builders capture, so the idle timer never runs out.

**Run kinds.** A run that opens or captures anything belongs to one of six kinds. The list is closed:

| Kind | What the run does | What “works” means with the built-in panel asleep |
|---|---|---|
| `panel` | Shows on the built-in panel or reads it: a panel sitting for cadence, full screen, EDR or physical qualification, OS capture of a window on the panel, Computer Use, a screenshot of the desktop | Needs the panel by definition; not measured |
| `virtual-window` | Opens native windows on a leased temporary virtual display | Starting asleep, the lease is established with no wake, each window lands on the leased display, and a five-second release `v1-game` run makes a surface submission in every second and yields its `realtime` engine capture |
| `virtual-screenshot` | Takes an OS screenshot of a leased virtual display or of a window on it | The image shows the game's current frame and is not blank or stale: two shots a second apart differ while the game moves |
| `offscreen` | Engine capture with no window | A `fixed` capture gives the same images as the awake control |
| `headless-chrome` | Chrome with `--headless=new` and an owned profile | The browser showcase's `fixed` capture completes on the hardware WebGPU adapter and gives the same checkpoints as the awake control |
| `simulator` | Drives the booted iPhone simulator through `simctl` or XCTest | One `ios-sim` function check passes as its awake control does |

**The measurement (WP8.1).** Each kind but `panel` is run twice on this Mac, once with the display awake as the
control and once starting with it asleep, with every wake and hold in its own path removed for the asleep arm.
The other builders wake the display constantly until this work package lands, so the arms run in the
repository's quiet window, taken once for all five kinds and kept under 15 minutes. The measurement refuses with
exit 75, before it asks for the window, when the built-in panel is not online (as under Screen Sharing), because
then nothing can be learned about it. An asleep arm counts only when CoreGraphics reports the built-in display
asleep at every sample from the run's start to its end, sampled at least once a second, and the power log
(`pmset -g log`) shows no display-on row and no user-activity or display-sleep assertion created by any process
in that interval. An arm that was woken by something else is void and is taken again. Each kind gets one of
three results: `works asleep`, `needs the display` (the control passed and the asleep arm did not), or `not
measured` with its reason, such as a refused Screen Recording grant. The record also notes what
`CGSSessionScreenIsLocked` read in each arm, as a witness only. The results are the helper's table, tracked in
the repository with the date and macOS version, and summarised in the module's provenance record. A kind that
is `not measured` is treated as needing the display.

**One helper decides.** `scripts/panel_hold.py` is the only code in the repository that wakes the display,
holds it awake or cycles its sleep. A caller states its run kind and a reason and gives the command or the
block to run. The helper looks the kind up in the measured table:

- A kind that works asleep runs with no wake and no hold. The helper never lights the panel for it, whatever
  the session-lock flag reads, because a sleeping display is not a locked Mac.
- A kind that needs the display gets a [panel hold](../GLOSSARY.md#panel-hold): the helper wakes the display,
  confirms the built-in panel reports awake, runs the command, and releases the hold when the command ends.
  The Mac never locks, but `CGSSessionScreenIsLocked` can stay true after a wake. The helper then cycles the
  display once (`pmset displaysleepnow`, three seconds, wake again), which is the recipe AGENTS.md carries
  today. The hold is tied to the life of the process that asked, so it ends when that process exits, fails or
  is killed, and a panel can never be left held by a run that is gone.
- A hold covers the part of a run that faces the panel, from its preflight to its last presented frame. Builds,
  exports, trace finalisation and reviews of the output run outside it, as `cloud_cadence_capture.py` already
  arranges.
- A hold asked for inside a hold takes no second one. A `panel` run with no built-in panel online is refused
  with exit 75 before any wake, as `scripts/panel_sitting.py` refuses today.
- Work that is not one command, such as Computer Use, takes a hold of a stated length in seconds.
- Keeping the Mac from idle system sleep without touching the display is a separate request to the same
  helper, so no script needs `caffeinate` for it.
- Every hold is recorded with its kind, reason, calling script, process and start and end times, in one
  per-user place outside any checkout, so one report covers every worktree.

The command form, for agents, shell and JavaScript callers, is
`python3 scripts/panel_hold.py run --kind <kind> --reason "<why>" -- <command>`. Python callers import the same
decision. `python3 scripts/panel_hold.py audit --since <duration>` reads the power log and the hold record and
prints each display wake and hold in the period with its process, whether a recorded hold explains it, and the
minutes the built-in panel was lit. It exits nonzero when a wake has no recorded hold. Worktrees that predate
this work package still wake the display themselves, so the audit is the lead's tool for a real builder hour
once the builders have taken main, and no item runs it.

**If virtual-display windows need the display.** macOS may stop presenting to every display, virtual ones
included, when the displays sleep. If WP8.1 finds that, a `virtual-window` or `virtual-screenshot` run gets a
hold for the length of that run and no longer: the lease no longer holds the display from allocation to
teardown regardless of what runs inside it. The builder then writes in the module log how many such runs an
ordinary hour holds and for how long, because the panel would still be lit for much of a busy hour and the
owner decides whether that is enough (see [the plan's assumption](PLAN.md#open-for-the-owner)). This work
package does not darken, dim or disable the built-in panel by another route.

**Call sites.** Every one of these states a kind and takes its wake and hold from the helper, or takes none.
Each proof keeps its assertions; only where the wake comes from changes.

- Leases and launchers: `scripts/background_launch.py`, `scripts/virtual_display.m`,
  `scripts/check_background_windows.py`, `scripts/session_windowed.py`, `scripts/host_lifecycle.py`.
- Built-in panel work: `scripts/panel_sitting.py`, `scripts/cloud_cadence_capture.py`,
  `scripts/apple_presentation.py`, `scripts/apple_display_proof.py`, `scripts/apple_governor_proof.py`,
  `scripts/render2d_crisp.py`, `scripts/render2d_edr.py`.
- SDK and interface proofs: `scripts/game_sdk_proof.py`, `scripts/sdk_outside_game.py`, `scripts/sdk_mcp.py`,
  `scripts/sdk_recording.py`, `scripts/sdk_publish_ready.py`, `scripts/sdk_tools_page.py`,
  `scripts/sdk_crowd_match.py`, `scripts/game_ui_status.py`, `scripts/game_ui_menu.py`,
  `scripts/game_ui_crowd.py`, `scripts/game_ui_sim.py`, `scripts/game_ui_crowd_sim.py`.
- Scheduled and browser checks: `scripts/exact_images_dispatch.py` (and `scripts/native_motion_schedule.py`,
  which uses its `device_command`), `scripts/check_water_browser.mjs`.
- Their tests: `scripts/test_background_launch.py`, `scripts/test_cloud_cadence_capture.py`,
  `scripts/test_apple_presentation.py`, `scripts/test_panel_sitting.py`.

A script that can run either on a leased virtual display or on the built-in panel states the kind of the run it
is making, from the lease it was given, and not a fixed one. The `exact-images` main-branch check runs
`exact_images_dispatch.py` as a Git blob pinned in `ORCHESTRATE.md`, across earlier revisions where the helper
does not exist. The dispatcher therefore takes no display wake and imports nothing from the helper, and the
same change moves the pin to the new blob.

**The rule for agents.** AGENTS.md's display bullet is replaced, in no more lines than it has now, by a rule
that says: the built-in panel sleeps when idle and is left asleep; only work that shows on it or reads it needs
it awake, and that work runs through the helper's command, which wakes the panel, holds it for that command and
lets it sleep after; agents never call `caffeinate` or `pmset` for the display themselves; the Mac never
locks, `CGSSessionScreenIsLocked` reads true while the display sleeps, and no agent ends `BLOCKED` for a locked
Mac or asks the owner to unlock it. It names which kinds were measured to need no wake.
`docs/CAPTURE.md` says the same where it describes unattended windows and panel sittings.

**Guard.** A CPU test run by `./dev check` fails when a tracked Python, Rust, JavaScript, Swift, Objective-C or
shell source file, or `dev`, other than the helper and its test, names `caffeinate`, `displaysleepnow` or a
power assertion that wakes or holds the display (`NoDisplaySleep`, `PreventUserIdleDisplaySleep`,
`UserIsActive`, `IOPMAssertionDeclareUserActivity`), and when the dispatcher blob pinned in `ORCHESTRATE.md`
does. It goes in with the migration, so it never fails on main.

## Ownership and lifetime

Core's `ClockedWorld` and native `WorldLane` own authoritative time and tick admission under
[C02](../../design/CONTRACTS.md#c02-time-and-committed-state--f1-coordinator-w1-world). AppKit owns the window, view and
display-link delivery. The existing `thrum-app` render actor owns surface configuration, late drawable acquisition,
presentation calls and serialized device reconstruction. Display-link target time supplies interpolation lead.
`thrum-render::FrameHost` owns bounded frame slots, submission, completion and submitted history under
[C06](../../design/CONTRACTS.md#c06-gpu-execution-and-lifetime--v1) and
[C07](../../design/CONTRACTS.md#c07-render-scene-views-and-temporal-data--v2-with-p4v3v4).

Graphics loss closes old-generation GPU admission while retained authority and control state survive. The actor
checks loss before and after drawable acquisition. A lost encoded frame abandons its encoder and timing reservation
without queue work or history publication. Healthy frame skipping retains its existing staging-flush behavior.
Replacement uses the platform's fresh device and capability record, detached preparation and generation-checked
publication with current scene inputs. Old slots retire without waiting on lost fences. Surface and device epochs
remain distinct. The held-drawable configuration refusal has one retry, followed by a recoverable unavailable surface.

Accepted WP1 proves this through arm-disabled, paused-loss and running-loss rows in the same diagnostic build,
including queue-call audit, retained PID/window, paused image equality and visible control response after recovery.
The [retained recovery evidence](../../../.orchestrate/evidence/render/mac-m1-recovery/README.md) owns those historical results.

### Running-world recovery under load (WP4)

The recovery fixture starts a resident world with `origin.elapsed()`. Its post-destruction health poll
reads the world's retained fault. On `ff151c16d` it reported 12 refused ticks. At 60 Hz that is about
200 ms of due work. The fixed clock enters overload when newly due ticks exceed the remaining capacity of
its eight-tick queue. The four-tick service limit and the test's ten-second liveness deadline are separate.
The world lane samples time on its own thread and advances without waiting for a GPU.

Give that same resident owner a test-controlled monotonic clock through the existing
`WorldClient::start_with_clock` path. Hold it fixed across setup, lifecycle acknowledgements, device
destruction and replacement work. After destruction and accepted controls, advance it by one tick and
wait for the owner to report that exact tick before preparing the successor. This orders the commit
inside the interval with no usable GPU. Use that time domain for the replacement frame's observation
as well. Wall time bounds waiting for acknowledgement or GPU completion. Keep the existing native test
coverage, including builds outside the Mac proving configuration. If the owner cannot commit the admitted
tick independently with this clock, trace and repair the actual dependency before accepting the proof.

## Numbered admission in the ordinary Mac window (WP5)

Select APPLE-PRESENTATION WP21’s three-report policy in the shipping governed 3D numbered window.
The render actor asks FrameHost for capacity. FrameHost owns the count across both render slots and
the deferred timing batches. Keep late drawable acquisition, tick-only service on refusal, and the
retirement of expired and already-served targets. A pending map alone can coexist with a free target.
A real outstanding render still owns that target. The fourth prospective report gets backpressure even
if a target is free. Preserve ordered drain and the surface/device transition boundaries, without runtime
allocation or a longer deadline. Other hosts retain their existing admission policy.

At all 1,115 stock refusals dispatch had at most the 3 ms already reserved for encode and submit.
Shortening the wait poll cannot recover those requests. Exercise the normal numbered actor with
controlled completion/report ordering and check its per-request decisions under a held map. Hand
SHOWCASE the shipping selection and a trace that joins request, target, submission and report.
For WP17’s refresh account, a timely fourth request records its target, three pending reports,
the busy-slot count and its report-capacity refusal before drawable acquisition. This lets WP17
attribute an empty interval even when a render slot was free. A present call from another request
still counts in the interval where it occurred.
Only WP8.6 takes the two attended, capture-off, OS-qualified windowed measurements.
[Window traces and timing delivery](../../../.orchestrate/evidence/SHOWCASE/WP8/mac-deferred-trial/README.md)

## Engine motion and console witnesses

WP2.1 consumes accepted T2 WP0's renderer-owned submitted-output tap and offscreen opportunity adapter. Actual
monotonic elapsed time drives the ordinary world/render/control paths and presenter admission. With the world
paused, normal semantic camera edits produce fresh submissions while committed authority remains paused.

The workload is the 1920×1080 noon valley with 120 Hz requested opportunities, a one-second initial hold, a
two-second 0°–36° pan and a one-second final hold. Join requested, accepted and submitted yaw to image/submission,
world/interpolation/history and device/surface identities. Retain complete lossless source frames and host-time
records with the 1× movie. Capture omissions make the interval inconclusive. The requested opportunity rate and
movie timestamps establish their declared engine observations.

Record console state before and after as witness metadata. Accept locked, unlocked and changing state, and retain
a reason when the observation is unavailable. Denied read-only Screen Recording preflights before and after under
identified launcher/driver permission identities establish independence from desktop capture. Missing, failed or
granted preflights leave that proof incomplete. No manual console-lock wait belongs in this protocol.

The builder removes the combined lock/permission gate in `scripts/capture_mac_m2_ungranted.py` and separates its
qualification from `scripts/capture_v1_runtime.py`'s historical `locked_permission_unavailable_qualified` summary.
Retain attributed launcher preflights and add the driver after-run preflight. The plan commissions the precise
regression controls and fresh WP2.1 run. Accepted lock witnesses remain valid capability history.

## Window output, panel cadence and trace tooling

WP2.3 integrates the existing T2 tap with the real CAMetalLayer window and normal callback/lease/present path.
A known colour/channel/row pattern establishes that captured bytes are the engine output consumed by the actual
surface submission, with format conversions declared. Pending-readback surface loss/replacement must reject stale
publication and resume healthy presentation. Capture observes the existing submission without acquiring or extending
a drawable lease. Its disabled arm retains direct presentation with zero tap targets, copies, readbacks, workers or
per-frame capture allocations. T2 retains bounded readback/writer ownership under [C12](../../design/CONTRACTS.md#c12-budgets-evidence-and-acceptance--t2-with-all-owners).

WP2.4 and WP2.5 qualify the cadence witness. The witness is the OS-reported presented time of each game drawable:
the `ca-client-presented-handler` table that Instruments records for the launched game. The evidence reads it as
CoreAnimation's record of when each drawable reached the screen, the value `MTLDrawable.presentedTime` exposes:
it sits on the refresh grid while handler callback times jitter, and WP2.5 validates it against the markers. The
game needs no change and no raw drawable bridge. Both 11 November traces hold it for every drawable in their
retained window, with three two-refresh intervals between them
([diagnosis](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/m2-display-event-diagnosis.md)). The Instruments display tables
are not the witness. Their kernel source emitted nothing in either trace while the rest of system-wide kernel
tracing worked, and the cause is not established. Export them with every recording: populated tables corroborate,
and empty ones are recorded without blocking.

WP2.4 is one reusable command that turns a trace into the witness result, built with no new recording. It derives
presented time per drawable through a conversion validated against the same-process markers with stated error,
joins drawables by ordinal to the game's submission records, and reports intervals as multiples of the display's
reported refresh period. A missing ordinal, a zero or absent presented time and an unfamiliar status are unmatched
samples, never presented frames. The command must reproduce the three retained two-refresh intervals from the
11 November tables.

WP2.5 is a fresh recording that covers the whole marked interval. Game Performance records as a ring buffer and
kept under three seconds on 11 November, starting after the pan began. The builder chooses a recording
configuration that is not windowed, or a window and instrument set whose retained rows span both `MacM2Whole`
markers, and proves coverage from the trace itself. A smaller instrument set is allowed when the witness table,
the same-process markers and display identity remain.

This re-plan grants six trace recordings across WP2.5 and WP2.2. Each has at most 16 seconds of recording, at most
75 seconds of finalization and finite export timeouts, and runs under the `gpu` lock. The 9 November allowance is
spent and is not renewed by renaming outputs. If the six are used without a qualified witness and both traced
arms, the builder stops with WP2.5 and WP2.2 open, and more recordings need a scoped re-plan.

After WP2.3, WP2.4 and WP2.5, WP2.2 runs matched capture-ON/untraced, capture-ON/traced and capture-OFF/traced arms
using the same release build, cooked root, recipe, extent and normal AppKit slider target/action sweep. ON arms retain
complete content motion and expose capture and tracing overhead. The OFF arm supplies shipping cadence through the
qualified witness: presented intervals for the full pan and both holds, attributed by game PID and by the window
record on the built-in display. The trace's display identity must list the built-in panel as the only display;
otherwise the window's display is identified separately. Every interval longer than one refresh period is listed
with its drawable, time and yaw, joined to the game's own records and investigated. Record run order and host load:
the lock covers the GPU, not other builders' CPU work, so name that load beside a missed refresh. An WP2.5
recording that meets every OFF-arm condition may serve as that arm.

These window, panel and tool rows need an unlocked active built-in display. They need no Developer mode change
and no new Instruments authorization: both 11 November recordings collected system-wide kernel events without a
prompt. Engine pixels require no Screen Recording grant. OS-window or compositor observation, when separately
required by APPLE-TILE, has its own attended permission identity. Callback targets, opportunities, submission, GPU
completion, image times, movie PTS and OS-reported presented times remain distinct measurements. The witness is
the presented time the OS delivers to the game process. It is not the kernel's display-swap record, scan-out or
photons. Input-to-photon and physical iPhone qualification require their own evidence.

## Cost, sequence and review

Reuse the existing world lane, render actor, FrameHost and T2 producer. Capture is opt-in with bounded asynchronous
readback and writer resources. Record complete observer costs and investigate visible hitches or comparable
regressions under the existing performance policy. Timing figures remain observations under this qualification.

WP2 needs only `T2-CAPTURE:WP0` and can complete on the current path. In module order WP3 follows Mac WP2 and needs
`APPLE-TILE:WP3`, then reruns motion, window-tap/tooling validation and all cadence arms on the integrated build.
It gets one recording per traced arm and no diagnostic recordings. COOKED-DRAW and T2 simulator WP2 retain their
separate ownership and qualification. Independent review of every required item closes each qualification work package.

## WP2 and WP3 qualification protocol

Moved from the module plan on 11 November 2026, when the plans took the orchestrate 1.7.0 shape.

The WP2 and WP3 work lists with their protocol detail. The plan carries a short list for each work package and points
here. The cadence witness was revised on 11 November 2026 after both commissioned traces returned empty display
tables.

### WP2 The cooked valley presents smoothly on built-in ProMotion

Uses [T2 capture](../T2-CAPTURE/DESIGN.md); `needs: T2-CAPTURE:WP0`. This is work package WP2 on the M3 Max.
Scene/framing identity only: [Ground E noon tile](../../../.orchestrate/evidence/v1-workload/g7-showcase/route-ground-e.png).
Its owner image review is not an acceptance gate. Judge quality against the JSON worded list and work package bar:
rock/ridge coherence, authored sphere sweep/exit, yaw-consistent settled endpoints, and no cut, snap or reversal;
record repeats, local holds and pauses at actual elapsed time. Use the same noon view and slow normal-control pan.
Preserve the historical `0d53d3aa` motion pass and decoded
38.3 ms untraced / 51.7 ms traced local holds in [evidence](../../../.orchestrate/evidence/render/mac-m2-pan/README.md).
That historical verdict does not pass the changed WP2.1 or a later build. Current proof is in the done-when file and [current evidence](../../../.orchestrate/evidence/render/mac-m2-current/README.md).

**Surface-path ordering:** WP2 qualifies the current path with only `T2-CAPTURE:WP0` as its delivery prerequisite;
windowed-tap and trace-tooling work can proceed before G3t. APPLE-TILE cannot gate any WP2 item. Its surface-graph/input-seam changes still require new qualification: Mac WP3 below
needs `APPLE-TILE:WP3` and reruns the full motion/cadence protocols on the changed assembly. Earlier verdicts qualify
only their recorded build. G3t D2.5/D3.5 separately require functional actual-window runs; those cannot replace Mac
panel cadence. No reverse Mac dependency is added to G3t. WP3 remains a required post-change V1 qualification, not
a reason to hold current-path WP2 open. 

- **WP2.1 unattended — current-build runtime content motion.** After T2-CAPTURE WP0, run the paused-world
  1920×1080 noon 0°–36° pan over two seconds, plus one-second settled endpoint holds, with 120 Hz requested offscreen
  opportunities. Use actual monotonic elapsed time and the normal semantic control/edit handler. Require denied
  read-only Screen Recording preflights before/after under identified launcher/driver permission identities. Record
  before/after console state as witness metadata, accepting either state and transitions, with unavailable
  observations recorded with a reason. Remove lock waits/refusals and request no grant. Retain every submitted
  output image,
  requested/accepted/submitted yaw and interpolation/history/sample IDs. Review the original sequence at 1× and
  native-size crops for coherent rock/ridge/sphere motion and record local holds. A fixed-step movie, endpoint
  redraw or three static parity images cannot replace this proof. This does not qualify AppKit/display cadence.
- **WP2.4 unattended — cadence witness command.** Build the reusable command described under
  [window output, panel cadence and trace tooling](#window-output-panel-cadence-and-trace-tooling), with no new
  recording, against the retained
  [capture-OFF](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/m2-presented-off-traced.tsv.gz) and
  [capture-ON](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/m2-presented-on-traced.tsv.gz) tables. It must find the
  two-refresh intervals at drawables 526→527 and 544→545 (OFF) and 558→559 (ON), and join 544→545 to the game's
  15.47 ms present-call gap in the retained capture-OFF surface records. Those traces start after the pan began,
  so the command must refuse them as cadence evidence for the whole interval.
- **WP2.5 attended setup — full-interval witness recording.** On the unlocked active panel, record the release
  game with a configuration that covers both `MacM2Whole` markers. Show full coverage from the trace itself, the
  validated time conversion, the ordinal join of every submission and the display tables' row counts. Recordings
  come from the six-recording allowance. Witness success alone does not pass the cadence item.
- **WP2.3 attended setup — shared windowed tap.** Integrate the T2 renderer-owned tap in the real CAMetalLayer
  window, using the normal callback/lease/present path. With a known colour/channel/row pattern, prove captured
  pixels equal the engine output consumed by the normal present pass (with declared format conversions) and bind
  that producer to the actual surface submission. This proves engine output correspondence, not compositor pixels.
  Show capture neither acquires nor extends a drawable lease; test surface loss/replacement with readback pending,
  stale-generation refusal and healthy fresh presentation. With capture OFF, prove the current direct present
  path remains, with no tap target/copy/readback/worker/per-frame allocation. Use `./dev check` under `gpu` for
  regressions and a retained actual-window scenario; occluded/offscreen substitution cannot qualify this item.
  This is integration/qualification of T2's existing producer, not a second recorder or GPU owner.
- **WP2.2 attended setup — capture-OFF panel cadence.** The built-in panel must be unlocked and active. The agent
  injects the normal AppKit slider target/action and reviews the output; the owner need not play. After WP2.3,
  WP2.4 and WP2.5 pass, run three matched arms:

  | Arm | Required proof |
  | --- | --- |
  | Capture ON, untraced | Complete host-time source sequence, one-second initial hold, two-second 0°–36° sweep and one-second final hold; requested/accepted/submitted yaw; review content at 1× |
  | Capture ON, traced | Same complete content interval; trace overhead versus ON/untraced; capture-versus-OFF observer comparison. Label any presented intervals **under capture** |
  | Capture OFF, traced | Shipping configuration's cadence claim, with ordinary direct output and no capture resources or work. Normal frame and pan markers join the complete input interval to the qualified witness |

  Keep build, release settings, preset, extent, recipe and fixed cooked root identical to WP2.1, or rerun WP2.1.
  Keep the 0.05° slider step and normal 5° keyboard action. Both traced arms use WP2.5's recording
  configuration and WP2.4's command. Compare ON/OFF traced arms for capture overhead and ON traced/untraced arms for trace
  overhead; record run order and load. No Screen Recording grant is required for engine pixels. Engine images
  exclude native controls and final composition.
- For the OFF traced cadence arm, require a fresh readable trace whose retained rows span both `MacM2Whole`
  markers. Identify the unique game PID and window and the built-in display. Every submission in the pan and both
  holds has one presented row or is reported unmatched. Report presented intervals in refresh periods and list
  each interval longer than one period with drawable, time, yaw, the game's own present-call record and host load.
  Handler callback time and frame-label continuity are not presented time. Historical traces do not qualify this
  run. A locked display, an uncovered interval, an unvalidated conversion or ambiguous attribution leaves WP2.2
  open; it does not block unattended visual work.
- Separate callback target, actual opportunity, actor acquisition/submit, GPU timestamps, engine image time,
  movie PTS and OS-reported presented time. Record unmatched samples, source/build, content, recipe, view
  resolution, display mode and run order/load. Kernel display swaps, scan-out, input-to-photon and physical iPhone
  timing or loss stay unmeasured. Native or compositor appearance needs separate attended evidence if a specific
  observation requires it. No raw drawable bridge, screen unlock automation or mandatory Screen Recording.

WP2 cannot close until **all five items** pass independent review. WP2.3, WP2.4 and WP2.5 must pass before WP2.2's
final qualification run. The witness change replaces the source of the cadence measurement; it neither waives
real-panel cadence nor extends any earlier verdict.

### WP3 The post-G3t Mac surface path requalifies runtime motion and built-in cadence

Delivery prerequisite: `APPLE-TILE:WP3`; module ordering also requires Mac WP2 done. This work package is split from the
former post-G3t WP2 obligation, with `replans: 4`, and preserves the complete acceptance bar. WP3 cannot start on T2 completion alone. Its transitive chain is delivered T2 Mac WP0/Chrome WP1 then G3t WP0–WP3,
including attended D2.5/D3.5 OS-window evidence (unlocked session and Screen Recording permission for that observer)
and diagnostic simulator endpoint/function checks. It does not wait on cooked simulator COOKED-DRAW WP1 or T2 WP2.
G3t retains the SDR tone/intermediate and only exposes G4 pre-tone input; the changed scheduling/input path still
requires the full requalification. Mac cadence continues to use capture OFF with its own attended panel setup.

- **WP3.1 unattended runtime motion.** Rerun the complete WP2.1 protocol on the integrated post-G3t-M3 release
  assembly with fresh build/shader/content/recipe identity. Apply WP2.1's denied permission preflights and console
  witness policy, accepting either state and transitions. Keep the elapsed-time pan, holds,
  source frames/crops, control/submission joins and worded visual inspection. No earlier verdict qualifies new output.
- **WP3.2 attended built-in cadence and observer arms.** Revalidate the WP2.3 windowed-tap correspondence,
  lease/loss and capture-OFF proofs on the changed path. Rerun WP2.5's qualified recording configuration and
  WP2.4's command and all WP2.2 arms on WP3.1's build: ON untraced, ON traced and OFF traced. Fresh presented times from the
  qualified witness, covering the full interval, qualify cadence only in OFF. Keep the unlocked active panel
  reason explicit. Functional window logs alone cannot pass. A tooling regression requires a scoped re-plan;
  this work package grants one recording per traced arm and no diagnostic recordings.

Both items need fresh independent review before final Mac qualification of the changed V1 path. Historical WP2
verdicts remain attached to their build. This split does not waive cadence.
