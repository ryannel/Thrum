# Mac frame runtime qualification

9 November 2026. Mac child of the [shared platform runtime design](../../design/modules/PLATFORM-RUNTIME.md#g3b-world-and-presentation-lifecycle--selected-partial-implementation)
and [bounded frame host](../../design/decisions/V1-BOUNDED-FRAME-HOST.md).
[Plan](PLAN.md) · [done when](DONE.json).
This document collects the existing Mac mechanisms and qualification boundaries, including the owner's console
witness correction. Independent review of this consolidated design is owed to the lead/loop.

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
opener keep their interactive defaults. Since
[WP13](#the-built-in-panel-is-for-panel-sittings-only-wp13-to-wp16) a run started by a builder, reviewer or
planner session cannot choose the attended launch for itself: it needs a panel sitting. Set the variable at the automation boundary so direct binaries,
children and watch/restart launches inherit it. In AGENTS.md give builders and reviewers the one-command
form, including ad hoc Cargo runs. Use orchestrate's existing role environment to apply the default to
agent launches in this repository. Standalone check, capture and MCP game entry points apply it themselves
even from a clean owner shell. For unattended native window checks and captures, the outermost repository
tool creates the display and passes its unique name in `THRUM_DISPLAY`. Give ad hoc builder launches the
same repository wrapper. Children, peers and watch restarts share their run's display. Existing offscreen
captures and headless-only commands need no display.

**Temporary virtual display.** The owner's decision on 5 December was “Tools make the hidden screen.”
A short-lived repository test helper probes the private `CGVirtualDisplay` API at runtime and owns one
extended, unmirrored display per run. Since [WP10](#one-shared-virtual-display-wp10) every run shares one
display and holds a run area of it, and this section's per-run display, its creation and its removal read as
that area. It needs no installed app, driver, privileged service or owner setup.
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
whose only writer is the launcher. [WP9](#bounded-leases-and-a-display-that-can-sleep-wp9) adds a limit and a
watch on the launching run, so a live launcher cannot hold a lease for ever. Drain the run's windowed children before releasing the display so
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
covers a game. That was assumed, not measured, until
[WP18](#whether-the-shared-display-is-needed-and-the-owners-pointer-wp18-and-wp19), whose record holds the
answer. Place proof windows on the run's virtual display with room for each to draw.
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

[WP10](#one-shared-virtual-display-wp10) replaces this section's slot lock and replacement checks: one shared
display fits WindowServer's single slot. The two WindowServer behaviours below still hold.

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

### Bounded leases and a display that can sleep (WP9)

Owner, 11 December 2026: the Mac display must be able to sleep. A Game SDK proof game launched through
`scripts/background_launch.py` never exited after its builder ended. Its orphaned launcher sat in
`subprocess.call`, so the helper's pipe never closed, the lease lasted 36 hours, and the helper's
`NoDisplaySleep` assertion kept the screen on throughout. Launcher death was the only end a lease had. Owner
rules: short display holds only, never long ones; the Mac never locks.

**Every lease ends.** The `virtual-display` helper is the lease's watchdog, because it is the one process outside
the launcher and the game. It ends the lease on the first of four conditions:

1. The launcher closes the pipe or dies (today's behaviour).
2. The lease's limit passes. The limit is fixed when the lease starts: 30 minutes by default, and a caller may
   name another limit up to two hours for a run known to need it. No lease is unbounded, and a nested call
   inherits its outer lease's deadline.
3. The launching run is gone. At lease entry the launcher records its ancestor processes up to, but not
   including, `launchd`, and passes them to the helper. When any of them exits, the run that asked for the window
   no longer exists. A launch deliberately detached from its shell therefore ends with that shell; an unattended
   window lives no longer than the command that asked for it.
4. The wrapped command exits (today's behaviour, through condition 1).

The watch must not poll in a way that keeps the helper busy, and it identifies each watched process so a reused
process ID cannot keep a lease alive.

On any end the helper does the same teardown as today, in the same order: stop the run's processes (`SIGTERM`,
then `SIGKILL`, so a hung game cannot hold the lease), confirm its windows are gone, release the display, and
exit, which releases any power assertion. When the helper ended the lease itself (conditions 2 and 3), it also
stops the launcher, which otherwise waits for ever on a command that no longer exists. The launcher gets the
chance to print a release receipt naming the reason (`limit` or `run_gone`) and exit nonzero, and is killed if it
does not. The helper exits within 30 seconds of the end condition whatever the drain reported, so a failed drain
cannot extend a lease. The reverse also holds: a launcher whose helper has died stops its command rather than
leave a game running with no display. The teardown order stays as it is.

A forced end releases the lease's hold exactly as a clean one does. Since
[WP10](#one-shared-virtual-display-wp10) the hold is a run area of the shared display, so the proof of a bounded
lease is the same in either session: the helper has exited, the run's windows are on no display, the helper's
assertion is gone, the area is free for the next lease, and no display was added. The display itself stays, as
[WP11](#a-display-kept-for-the-boot-and-a-creation-budget-wp11) describes. The live proof runs unattended in whichever session the Mac
is in and never waits for Screen Sharing to disconnect; only the sleep measurement below needs it disconnected.

**Checks that do not test a window render off-screen.** A lease needs the shared display, which adds a screen
beside the owner's, and it needs WindowServer to keep drawing. A proof needs a lease only when it asserts on a real
window, surface presentation, cadence or screen recording. Everything else uses the existing off-screen paths
(`thrum-app`'s off-screen adapter, the SDK tool's off-screen mode and MCP target, T2 engine capture), which need
no display and run while the display sleeps. Thirteen sites outside this module's own check script lease a
display today:

| Script | Lease site |
| --- | --- |
| `scripts/apple_presentation.py` | `native_entry` for windowed checks |
| `scripts/game_sdk_proof.py` | `native_entry` unless an activator is given |
| `scripts/game_ui.py` | `native_entry` for `second-app` on the Mac |
| `scripts/game_ui.py` | `native_entry` for menu and `window` modes |
| `scripts/mesh_stage_proof.py` | `virtual_display` around the launch cases |
| `scripts/ray_tracing_proof.py` | `virtual_display` around the launch cases |
| `scripts/sdk_crowd_match.py` | `native_entry` for every mode but `template` |
| `scripts/sdk_mcp.py` | `native_entry` for the native target |
| `scripts/sdk_outside_game.py` | `native_entry` for `mac-metal` and `restart` |
| `scripts/sdk_publish_ready.py` | `native_entry` for `mac-metal` |
| `scripts/sdk_tools_page.py` | `native_entry` for `mac-metal` |
| `scripts/session_match.py` | `native_entry` for the windowed action |
| `scripts/showcase_frames.py` | `virtual_display` around the Mac window |

WP9 reads what each site's proof asserts and records, for each, whether it keeps its lease and why, or moves
off-screen. A site moves only when every assertion it makes survives unchanged without a window. A site whose
owning module's item names a window, a surface submission or presentation keeps its lease; if moving it would
need that item reworded, leave the site, and note it in the log for that module's planner. A site with both
kinds of assertion leases only around the part that needs the window. A lease never spans a build or package
step: a site that builds and then opens a window, as `scripts/sdk_publish_ready.py` does today, builds first and
leases only around the window, so the default limit covers it. The record is test data under
`tests/fixtures/platform-runtime-mac/`, and a CPU test fails when a script under `scripts/` leases a display without a row in it, so a new
caller is classified when it is written. `docs/CAPTURE.md` and AGENTS.md tell builders the same rule for ad hoc
runs: a game run that does not test its window, such as a sound or simulation proof, runs off-screen, and the
wrapper is for runs that need the real window. The incident's game was one of these.

**The sleep assertion is measured once.** Nobody has measured whether a virtual display keeps rendering and
capturing while the built-in panel is asleep. WP9 measures it once on this Mac, with Screen Sharing
disconnected, in three arms that each run one ordinary windowed game on a leased display for at least ten
seconds of measurement:

| Arm | Built-in panel | Assertion |
| --- | --- | --- |
| Control | awake | held, as today |
| Asleep before the lease | asleep before allocation and throughout | none |
| Falls asleep during the run | awake at allocation, asleep for the measured interval | none |

Each arm records the panel's sleep state sampled through the interval, the game's surface submissions and
display-link callbacks, and the output of a window capture taken during the interval. Prefer a time when the
panel is already asleep; otherwise `pmset displaysleepnow` may blank it for the measurement, and nothing wakes
it afterwards. The decision is mechanical. If both no-assertion arms keep the panel asleep throughout, submit at
least 90% of the control's frames and produce the capture, the helper stops taking the assertion and its IOKit
power code goes. Otherwise the helper keeps the assertion, the record says which arm failed and how, and no
lease may then name a limit above the default, because every lease is a display hold. The measurement is not
repeated by any check; a record under `tests/fixtures/platform-runtime-mac/` holds the three arms and the decision, and the helper's ready receipt
states whether it holds the assertion so a test can compare the two.

### One shared virtual display (WP10)

Owner, 12 December 2026, after two reboots: "We want 1 virtual display that's shared and a robust mechanism in
place for its use across multiple builders." The outcome asked for: no run ever creates a new display identity;
the Mac stays healthy over days of builds; no root; background windows still don't take over the owner's screen
or keep it awake. This section replaces the display-per-run lease of WP6 and WP7 and the identity pool first
planned for WP10.

**What went wrong, twice.** macOS keeps a ColorSync profile and a WindowServer UUID mapping entry for every
display identity (vendor, product and serial) it has ever seen, root-owned and never pruned. The helper gave
every lease a new identity (`serialNum = getpid()`), so both grew with every run, to 787 display UUIDs and 522
profiles, until `colorsync.displayservices` spun and every display query hung
([handoff](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP9-handoff.md)). After that reboot a
[probe](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP10/identity-probe.md) showed that the display UUID
follows the identity and that leasing a known identity again adds no record. The first WP10 build then gave
leases a pool of six constant identities. Its
[live run](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP10/identity/20261212-045054/) leased one identity
forty times in a row without fault, every lease reporting the same UUID. It then started three leases together,
each creating its own display on a different identity; all three helpers timed out, display queries hung again,
and the Mac was rebooted a second time. What is known to be safe on this Mac is therefore one identity, and one
display created at a time. The design does only that.

[WP11](#a-display-kept-for-the-boot-and-a-creation-budget-wp11) replaces three things in this section: the
removal of the display after an idle minute, the automatic start of a new host with a new display whenever one
is gone, and the live proofs that waited for the host to exit or killed it. Where this section and WP11
disagree, WP11 holds.

**One display, one identity, one process that creates it.**

- The **shared virtual display** has one identity, fixed in the source: vendor 505, product 1, serial
  `0x54480001`, which this Mac already knows as UUID `C3BD1722-E9CE-4CD4-9ACC-4115902043E2`. Its name and its one
  mode are constants too. No argument, environment variable, fault mode, process ID, time or random value enters
  any of them.
- The **display host** is the only code that creates a virtual display, in this repository and in the games
  repository (`/Users/ryannel/Workspace/thrum-games`). There is at most one per user, held by a kernel lock for the host's life, so two displays are never created at once whatever starts
  together. The first lease that finds no host starts one. The host belongs to no run: it survives the end of the
  run that started it, and needs nothing from that run's checkout once it is running.
- A lease never creates a display. It asks the host for a hold over a per-user local connection, and the open
  connection is the hold, so the kernel releases it when the holder dies.
- The host keeps the display for the rest of the boot, as WP11 describes. Runs that follow one another reuse
  it without a display being added or removed. Nothing is installed: no login item, no service, no root.

**Run areas.** macOS can stop presenting a window that other windows fully cover, so runs that share a display
must not cover each other. The display is a two-by-two grid of four **run areas**, each 1728×1117 points at
HiDPI, the size a lease's own display had, so no proof's window sizes or drawable sizes change. A lease holds one
area, the host is the one authority for which are held, and two leases held together never hold the same one.
`thrum-app` places an unattended window inside the area where it used the selected screen's visible frame: the
area less any part of it the menu bar covers, so a window in the top row is never pushed into the area below.
Within its area a run arranges its own windows as before, and a window fully covered there is still deferred as
WP6 describes.

**The area is part of the display selector.** A lease puts the shared display and its area in the one value of
`THRUM_DISPLAY`, and adds no other variable for it. Many scripts copy a fixed list of lease variables to their
children (`THRUM_BACKGROUND`, `THRUM_DISPLAY`, `THRUM_VIRTUAL_DISPLAY_ID`): `with_lease`, both `open_background`
forwarders, `scripts/apple_presentation.py`, `scripts/game_ui.py`, `scripts/run_v1_showcase.py` and the game's
`scripts/game.py` among them. Because the area is inside a value they all already pass, none of them changes and
a caller written later cannot drop it. The area therefore reaches children, peers, watch restarts and
LaunchServices bundles across `open` exactly as the selector does. A `THRUM_DISPLAY` value that selects the
shared display by its name alone or by index carries no area, and an unattended window given one refuses to open
and says so. A selector for any other display reads as WP6 describes.

**The games repository creates no display.** The V1 showcase game carries its own copy of the WP6 launcher and
helper (`v1-game/scripts/background_launch.py` and `v1-game/scripts/virtual_display.m`, whose identity is its
process ID), and `v1-game/scripts/game.py` and `v1-game/scripts/showcase_frames.py` lease through it. WP10 removes
both copies. The game's scripts lease through `scripts/background_launch.py` of the Thrum checkout they run
against: the sibling `thrum` folder they already use as the engine, which under `scripts/game_gate.py` is the
checkout being verified. A game window is then a lease like any other, with the same host, areas, limits and
failures, and the game follows the engine's launcher with no copy to keep in step. The game's
`scripts/background_launch.mjs` only forwards the lease variables across `open` and stays. A game added to the
games repository leases the same way; no file there may name the `CGVirtualDisplay` API.

When every area is held, a lease waits for the next one freed, for up to five minutes, then returns the deferred
result (exit 75) naming the full display. The lease limit runs from the grant. A caller can no longer choose the
display's scale, because the display has one mode.

Not measured: that macOS accepts the four-area mode (6912×4468 pixels). The build measures it once. If macOS
refuses it, the grid is the larger of two areas stacked (3456×4468 pixels) and one area that it accepts, fixed as
a constant from then on, and everything else here holds with more waiting.

**The helper keeps its WP9 role.** Each lease still has its own `virtual-display` helper, the lease's watchdog:
it ends the lease on the launcher's death, the limit or the launching run's end, stops the run's processes,
confirms its windows are gone, and holds the display-sleep assertion for the life of the lease and no longer. The
one change is that it asks the host for an area instead of creating a display. The helper, not the launcher,
holds the connection, so a killed launcher's area stays held until its windows are drained. The host never holds
a sleep assertion. A simulated fault (`THRUM_VIRTUAL_DISPLAY_FAULT`) is answered by the helper before it asks the
host, so a fault-injected run never touches the shared display.

**What happens when something fails.**

| Event | Outcome |
| --- | --- |
| A game hangs, a launcher is killed or stopped, the limit passes, the launching run ends | As WP9: the helper stops the run and releases its hold. The area is free and the display stays for the other runs. |
| A lease's helper is killed | Its connection closes without a release message. The host stops that run's process group itself and grants the area again only once that is done. |
| The host dies or is killed | The display goes. Every helper sees its connection close and ends its lease at once with the reason `display_gone`, stopping its run so no window stays on the owner's screen; the launcher exits nonzero. The next lease starts a new host with the same identity, which creates the display again only within WP11's creation budget and load gate. |
| Several leases start and no host is running | Each may try to start one. The kernel lock admits one, and the others connect to it. |
| A lease arrives as the host is exiting | Its connection fails or closes before a grant. It starts over, within its five-minute wait. |
| The Mac restarts | Nothing to recover. Locks and connections end with the kernel. A lock file or socket file left on disk is not a host; only a held lock is. The first lease starts a host. |
| macOS will not create or configure the display | The host creates nothing more, releases any partial allocation and exits. Each waiting lease returns the deferred result naming the failed operation, the macOS version and the remedy, before any game window opens. |
| Display queries are not answering | Before it creates a display the host times one display-list query. With no answer in 10 seconds it creates nothing, and leases return the deferred result saying display services are not answering. A wedged Mac is never pushed further. |
| The display reports an unexpected UUID | A per-user record, outside any checkout and surviving a restart, holds the one UUID the shared display has been given. If the display reports another, the host removes it and grants nothing, and leases return the deferred result naming the cause and the remedy (update the helper for this macOS). The record never holds a second UUID, so a change in macOS shows as a named failure on the first run. |
| The host and a helper come from checkouts that disagree on their protocol | They exchange a version first. On a mismatch the lease returns the deferred result naming the checkout to update. The running host is never replaced automatically, as WP11 describes. |

**Screen Sharing.** WindowServer's single `T-*` slot beside `Screen Sharing Virtual Display` fits one shared
display, so leases no longer serialize there and the slot lock goes. After a host has gone, WindowServer may
keep the helperless display listed until the next host creates the same identity. Not measured: that the same
identity replaces it cleanly. The live proof passes in that session too.

**What this replaces.** One display per run, per-run display names, the wait for a new display in the screen
list and for its removal at each lease's end (WP6); the Screen Sharing slot lock and replacement checks (WP7).
A release receipt reports the area freed, not a display removed. What WP6 settled about the window itself
(nonactivating, ordered behind, never on the owner's screen, occlusion reported and deferred) and what WP9
settled about a lease's end are unchanged.

**Limits.** No step needs root. The tools never delete or edit macOS's display records, never restart a system
daemon and never wake the display. Records made before WP10 stay; clearing them is a one-time choice for the
owner and nothing depends on it. A checkout from before WP10 still creates a display per run; WP11 says how
those are found and stopped.

**Proving it without risking the Mac.** Tests fake the display allocation and never create a display. Live
proofs go through the host like any run, so they too create one display at a time. A live proof first times a
display-list query and confirms no helper from an older checkout is running; it repeats the query between its
parts, and at the first one that takes over 10 seconds it creates nothing further, ends its leases and reports an
unhealthy Mac. That result is reported, not retried. Each live item's command runs the shared-display CPU
tests first, so trying it on a checkout without WP10 fails there and opens nothing.

### A display kept for the boot, and a creation budget (WP11)

Owner, 12 December 2026, after the Mac wedged a third time: fix this properly; the goal is an efficient,
reliable delivery process. The outcome asked for: a boot creates the shared display at most a handful of times
however many runs, checks and tools use it; the tooling refuses to create more beyond a small per-boot budget
and when the ColorSync daemons are already overloaded, failing clearly instead of wedging the Mac; old
checkouts can't create per-run displays. Kept from before: no root, no takeover of the owner's screen, and the
real display can still sleep.

**What went wrong, the third time.** WP10 fixed the identity, so macOS's records stopped growing, but its host
removed the display after an idle minute and the next lease created it again. On this macOS every
`CGVirtualDisplay` that is created leaves WindowServer asking `colorsync.displayservices` for display profiles
about twice every 5.05 seconds, and removing the display does not stop it: the requests continue until
WindowServer restarts. On the morning of 12 December one boot created 33 displays (3 by a checkout from before
WP10, 30 by the host in 94 minutes). WindowServer then asked about 13 times a second, display services could
answer about 9 with one display online and about 4.6 with two, the queue in WindowServer grew without bound,
and display queries hung. Restarting the daemons did nothing, because the queue is in WindowServer.
([Investigation](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP11/colorsync-load.md), copied from
`tmp/display-investigation/colorsync-load.md` in the main checkout by WP11's builder.) The harm is per creation
and lasts the boot, so the design counts creations and makes them rare.

**The display is kept.** Once created, the shared display stays until the user logs out or the Mac restarts.
The display host has no idle exit: with no lease held it keeps the display and waits, holding no sleep
assertion and doing no periodic work. A boot in which nothing goes wrong therefore creates the display once,
however many leases, checks and tools use it and however far apart. The display is removed only when the host
ends: at logout or shutdown, when it is killed, or by the stop command below.

**The creation budget.** A per-user record, beside the UUID record and outside any checkout, counts the
displays the host has created in the current boot, which it tells from earlier boots by the kernel's boot time.
The host adds to the record before it creates a display, so a creation that crashes the host is still counted.
The budget is five creations a boot, a constant in the source that no argument, environment variable or file
raises. With the budget spent the host creates nothing: each lease returns the deferred result (exit 75) naming
the budget, the count and the remedy, which is to restart the Mac, and no game window opens. A record the host
cannot read counts as a spent budget, and the refusal names the file. Five allows the first creation, a host
that crashed or was stopped a few times, and nothing like the cycle that wedged the Mac: by the measurements
above five creations bring WindowServer to about 2.4 requests a second, half of what display services can
answer with two displays online.

**The load gate.** The budget counts only what the host created. A display created by anything else, such as
an old checkout, loads WindowServer the same, so before each creation the host also reads how busy the ColorSync
daemons are and creates nothing when they are already as busy as a spent budget would make them. The reading
is taken without root and changes nothing: either the rate at which `colorsync.displayservices` logs display
requests, or the processor share of `colorsync.displayservices` and `colorsyncd`, over a few seconds. The
builder chooses the one that separates the readings below most clearly and fixes it and its threshold as
constants. Three readings on this Mac set the threshold, kept as test data under
`tests/fixtures/platform-runtime-mac/`:

| Reading | When | Known so far |
| --- | --- | --- |
| Overloaded | the wedged boot of 12 December | about 8.9 requests a second, served back to back; display services at about 60% of a processor and `colorsyncd` at about 37% |
| Healthy, no creation yet | after a restart, before the first creation | about 0.4 requests a second on the earlier boot |
| Healthy, one creation | the same boot, the shared display online | not measured |

The threshold is the reading a spent budget would give: the reading before any creation plus five times the
rise the one creation caused. It must lie below the overloaded reading. If it does not, the builder lowers the
budget until it does, to no fewer than three, and logs the readings; if three does not fit either, the builder
stops and reports them. At or above the threshold the host creates nothing and each lease returns the deferred
result naming the reading, the threshold and the remedy (restart the Mac; do not retry). When the reading
cannot be taken, the host also creates nothing and says why. The gate and the budget apply only to a creation:
a lease to a host that already has the display is granted whatever the reading and the count, because it adds
no load.

A refusal is never retried by the tools. A host that refuses answers the leases that are waiting and exits, as
WP10's refusals do, and nothing starts hosts in a loop. A lease's status report gives the boot's creation
count, the budget and the last reading, so a builder or the lead can see how much is left, and the checkout and
commit the running host started from, so a reviewer can see whether a live proof exercised the code under
review.

**Replacing the host.** A running host keeps the code it started with for the rest of the boot. When a lease
from a checkout with a different protocol meets it, the lease returns the deferred result and names the stop
command; nothing replaces a host automatically, because two checkouts taking turns would spend the budget. The
stop command ends the host on request, refuses while any lease is held, and says that the next lease will
spend one creation. The protocol changes only when a lease and a host could no longer understand each other.

**Old checkouts.** Two kinds of older code can still create a display.

- A checkout with WP10 but not WP11 (`602f571f3` up to WP11's merge) creates a display through its own host and
  removes it after a minute. It shares this design's per-user state, and WP11 uses that: the new host holds the
  lock the old host needs for as long as it lives, a new host answers an old lease with a protocol mismatch,
  and when no new host is running the state is left in a form the old host cannot start from. So a WP10
  checkout creates no display whether or not a new host is running, and its lease ends nonzero before any
  window opens. The new tooling keeps the one UUID record.
- A checkout from before WP10 compiles its own helper and creates a display per run. It shares nothing with
  this design, so nothing outside it can refuse on its behalf. Such a checkout is stopped by being found: a
  checkout audit lists every worktree of this repository and of the games repository, and any other path it is
  given, and names each one whose scripts can create a display other than through the current host. It decides
  by what the code in the checkout can do, not by recognising known files or revisions: a checkout passes only
  when nothing in it creates a virtual display except a display host that speaks the current protocol, so a
  worktree at any revision from `d0650f6bc` (WP6, the first to create a display) up to WP11's merge is named,
  as is a copy of the helper anywhere in the games repository. It exits nonzero when it names any. It reads
  files and changes none. A scratch clone is not a worktree, so the lead passes its path. The lead runs it before builders start again
  after WP11 merges, and brings each named worktree up to `main` or removes it; `docs/CAPTURE.md` and AGENTS.md
  say that a builder whose checkout the audit names takes `main` before it opens a window. On 12 December
  eight of the repository's fifteen worktrees were of this kind. A display such a checkout creates anyway is
  caught by the load gate, which then refuses further creations by the host.

**What is unchanged.** The identity, the run areas, the selector, the helper's role, WP9's lease ends and the
failure table of WP10 stand, apart from the rows this section names. A host that dies still takes the display
with it, and the next lease starts a new host; that creation is counted and gated like any other.

**Not measured.** Whether the kept display survives the Mac sleeping and waking, and Screen Sharing connecting
and disconnecting. If either removes it, the host ends as for any lost display and the next creation is
counted, so the worst case is a spent budget and a clear refusal, not a wedged Mac. The builder logs either
if it is seen. Whether an idle kept display lets the built-in panel sleep is measured by WP11's live proof.

**Proving it without creating many displays.** Every case that involves a host dying, a spent budget, a busy
reading, a second boot, an old checkout or the stop command is proved with allocation, the boot time and the
reading faked, in a state folder of the test's own, and creates no display. The WP10 host is exercised from
its own source at `602f571f3`, read from git, with its allocation faked. The live proof creates at most one
display, and none when a host is already running. From WP11 on, no live check kills the host, stops it or
waits for it to exit: the arms of `scripts/check_background_windows.py` run on whatever host is running and
each one asserts that the boot's creation count rose by at most one while it ran, and not at all when a host
was running at its start. The parts of the `shared` arm that waited for the idle exit and killed the host are
replaced by the faked cases. WP11's whole build stays within one boot's budget. The live proof needs a boot in
which the gate admits a creation, so the Mac is restarted after the 12 December overload before it runs; if
the gate refuses, the builder records the reading and stops, and does not ask for anything to be killed.

### Every way to spend a creation is counted, and a failure is reported once (WP12)

Added 13 December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december),
findings SC2-1 and SC2-2 and the medium SC2-4. WP11's budget holds for a host that runs as designed. Three
paths go round it.

**A host that fails is started again.** WP11 says a refusal is never retried and nothing starts hosts in a
loop. That holds only for a refusal the host raises itself. When the host ends any other way (the `screens`
helper exits nonzero, its output or the display child's does not parse, a key is missing), it records nothing,
its error output is thrown away, and the waiting lease starts another host, up to five times. Each start that
fails after the creation was counted spends one more creation, so one lease on a Mac that is already
struggling can spend the boot's budget and then report only that the host did not answer. A host that merely
lost the start race to another counts as a failed start too, so leases that start together can give up while
the winner is still starting. From WP12:

- Any failure of a host after it starts is a recorded refusal that names the failure, and the host's error
  output is kept in its log. The waiting lease returns the deferred result (exit 75) with that reason and the
  log's path.
- A lease starts no further host once a host it waited on has counted a creation. That includes a host that
  was killed and could record nothing: the lease returns the deferred result naming the log. A later lease
  starts a new host, whose creation is counted and gated as WP11 says.
- A host that lost the start race is not a failed start. Leases that start together wait for the one winner.

**A refusal that will recur is rediscovered by creating again.** Two refusals come after a creation has been
counted and will come again for the rest of the boot: a display whose identity differs from the recorded one,
and the display child's own deferral. Each new lease starts a host that creates the display, finds the same
refusal and exits, so one such cause spends the whole budget. From WP12 the boot's record holds the refusal,
and the gate returns it to every later lease of that boot without creating anything. A display that did not
appear in time is not held, because the Mac's load decides it. A new boot clears the record.

**An old host or checkout keeps looser numbers.** A host keeps the code it started with for the boot, and a
lease checks only its protocol, so when main tightens the budget or the threshold a running host goes on
using the old ones: on 12 December the live host held a threshold of 2.37 after main had lowered it to 1.39.
And the checkout audit passes any checkout whose budget is an integer, whatever the integer, and never reads
the threshold. From WP12:

- A lease states its own checkout's budget and threshold, and the host applies the lower of each from then on.
  Nothing a lease states can raise either, which keeps WP11's rule that no argument, variable or file raises
  the budget. The status report gives the values in force and where each came from.
- The audit names a checkout whose budget is larger, or whose threshold is higher, than those of the checkout
  it is run from, and one whose values it cannot read as literal numbers.

**What this does not reach.** A checkout from before WP10 runs its own code and creates a display for every
run. Six of the repository's 22 worktrees were of that kind on 13 December. Nothing in a current checkout can
refuse on their behalf, as WP11 says. They are stopped by being brought to main or removed, which is the
lead's, and by the audit running whenever a builder starts, which is the orchestrate script's and has gone to
its maintainers. The load gate remains the backstop.

**Proving it.** Every case is proved with allocation, the boot and the reading faked, in a state folder of
the test's own, as WP11's are. WP12 creates no display, runs no live arm of
`scripts/check_background_windows.py` and does not stop or replace the running host, so it spends nothing from
the boot's budget. The new host code takes effect at the next logout or restart.

### Reading Mac system reports (WP17)

Another app can put arbitrary bytes in an assertion name or command line. In the Mac Python checks and
probes, decode captured system reports as UTF-8 with replacement for malformed bytes on both stdout and
stderr. Keep valid text and line boundaries so one bad name cannot hide a hold or lower a load reading.
Apply this at the tool boundary, keeping existing exit, timeout and parsing rules. Thrum's own protocols
and files keep their existing decoding.

This covers the idle host test and both background-window assertion queries, the wake log, the display
host's ColorSync log and the background checks' process and idle readings. Include the same system-wide
reads across the scripts for Mac qualification, capture and cost reporting (including recipe and showcase
power reports) wherever they read `pmset -g`, process tables from `ps`, `ioreg` or `system_profiler`.

### Whether the shared display is needed, and the owner's pointer (WP18 and WP19)

Owner, through the lead, 18 December 2026. The owner keeps losing their mouse pointer. The shared display is an
extended display of 3456×2234 points that macOS arranges beside the built-in screen, which is 1728 points wide,
and nothing on the built-in screen shows that it is there: the pointer slides off the screen's edge onto it. On
18 December it was at x=4889. The owner asks whether the display is needed at all, because a game built on the
SDK (thrum-environments) kept working while its window sat behind their other windows.

**What was assumed.** WP6 put unattended windows on a display of their own, and WP10 gave runs separate areas of
it, for one reason: "macOS can suspend presentation when another window fully covers a game." Nothing in this
repository records a measurement of that. What is recorded is narrower: with the panel asleep a leased window's
surface reports every acquisition occluded and presents nothing
(`tests/fixtures/platform-runtime-mac/lease-sleep-measurement.json`, 1,794 of 1,794), and the game already
counts acquisitions the surface reports occluded. WP18 measures the assumption once. Its record carries one of
two outcomes, `behind` or `keep`, and what is built next follows from it.

**The measurement (WP18).** One light release game from this workspace, such as the SDK's 2D starter, so that
the Mac's load does not decide its cadence; the record gives its GPU and CPU frame cost. One set is four arms,
each measured for at least twenty seconds, with the built-in screen online as the main screen and awake
throughout:

| Arm | Display | Window |
| --- | --- | --- |
| Control | a leased run area of the shared display | as every leased run's is today |
| Covered | the built-in screen | ordered behind every other window, and wholly covered by an opaque, input-ignoring window of another process that is itself behind the owner's windows |
| Behind | the built-in screen | ordered behind every other window, with no cover of the test's own; the record says how much of it the owner's windows left showing |
| Two | the built-in screen | two games at once, overlapping each other, both covered as in the second arm, as the Mac-to-Mac windowed match needs |

For each game in each arm the record gives the display and its reported refresh rate; AppKit's occlusion state
for the window and the share of it other windows covered, sampled through the interval; display-link callbacks,
drawable acquisitions, those reported occluded or timed out, and presented frames; the median, 95th and 99th
percentile interval between presents and the share of intervals one refresh period long (from half a period to
one and a half); the surface's point extent, pixel extent and backing scale beside those asked for; and two
captures of the window taken at least a second apart by an observer outside the game, as WP9's measurement took
one. It also gives the panel's sleep state and the Mac's load through each interval.

A game in an arm is **right** when all four hold:

1. Cadence: its display-link callbacks and its presented frames, per second, are each at least 90% of its
   display's reported refresh rate. On the built-in screen that is its 120 Hz, not the shared display's 60.
2. Pacing: its share of present intervals one refresh period long is at least 90% of the control's share.
3. Surface: its point extent, pixel extent and backing scale are those asked for.
4. Recording: both captures were produced at the window's pixel size, neither is blank, and they differ from
   each other.

A set whose control is not right by 1, 3 and 4 is void: the Mac was too busy, or the leased route was broken,
and the set says nothing about covering. The builder takes at most three sets and keeps every one in the
record; the first that is not void decides. The outcome is `behind` when every game in the three built-in arms
is right, and `keep` otherwise, including when all three sets were void. The 90% is WP9's bound, and the
decision is mechanical: the builder does not weigh it. The measurement is not repeated by any check.

The built-in arms open their windows as WP6's unattended launch does with no display selected: nonactivating,
ordered behind, on the main screen. They take a short hold of their own for the length of a set, which is the
"work that shows on the built-in panel" AGENTS.md allows, and wake the panel once if it sleeps. They leave the
owner's windows, keyboard focus, pointer and Space alone, and the record shows the frontmost application and
key window unchanged. The control goes through an ordinary lease, so the measurement creates at most one
display, and none when a host is running. With Screen Sharing connected there is no built-in screen to measure:
the arm measures nothing and exits 75.

The measurement is taken before WP13 merges. WP13's decision refuses an unattended window with no lease in a
role run, which is what the three built-in arms open, and once the record exists nothing opens such a window
again.

Not measured, because producing them would take over the owner's screen: a game window on a Space the owner is
not on, one behind an app in native full screen, and Mission Control. The record lists them as not measured.

**When the outcome is `behind`.** Unattended real-window runs move behind the owner's windows on the main
screen, and the shared display is retired, as the owner asked. That reaches more than this section: a lease
keeps its limit, its watchdog and its hold but no longer asks a host for an area; WP6's deferral of a fully
covered window goes; the display host, the creation budget, the load gate and the run areas go, with old
checkouts stopped from creating the display again; leased windows then run at the built-in screen's 120 Hz
where they ran at 60; the three states above need an answer; and WP13's decision table, the panel watch's
finding and WP16's leased route are all worded for a shared display. A planner writes that work from the
record, in WP19's place. No builder starts it from this section.

**When the outcome is `keep` (WP19).** The display stays, and the owner's pointer stays off it. The **pointer
guard** is one small per-user process, separate from the display host for the reason the panel watch is: a
fault in it must never end the host or cost a display creation. The host's code does not change, so no running
host needs replacing and the protocol stays as it is. Any lease and the status command start the guard when the
shared display is online and no guard is running; a lease never waits on it or fails because of it. It runs
for as long as the display is online, whichever checkout's host made it, and exits when the display leaves
the display list. One kernel lock admits one guard. It holds no assertion, shows no window, and never connects
to or signals the host. It does two things.

- **It keeps the shared display at a corner.** macOS lets the pointer cross wherever two displays share an
  edge. The guard places the shared display so that it meets the owner's displays at a single corner point and
  shares no length of edge with any of them, so the pointer can leave the owner's screens only by being pushed
  diagonally through that one point. It never moves an owner's display, changes the main display or touches
  mirroring, which keeps WP6's rule that the physical arrangement stays in place. It places the display only
  at a moment when no window is on it, because a run compares its windows with its area and must not see the
  display move under them; windows on a display are readable without any permission. It places it again
  after macOS reports a reconfiguration (a display plugged in or removed, Screen Sharing connecting, the owner
  rearranging) that leaves an edge shared. The range is the built-in screen alone, the built-in screen with
  one external display beside or above it, and `Screen Sharing Virtual Display` as the session's only screen.
  Which corner is the builder's choice, recorded with its reason. Not measured: that macOS accepts and keeps a
  corner-only arrangement of a `CGVirtualDisplay`. If it does not, the guard uses the shortest shared edge
  macOS keeps, fixed as a constant, and the return below carries the rest.
- **It returns a pointer that gets there.** A pointer on the shared display is moved to the nearest point of
  the owner's displays within one second, whether or not a button is held. A pointer on an owner's display is
  never moved. No leased run needs the system pointer on its window: WP6 moved input to window-addressed
  events, and the one proof that needs a real pointer (`scripts/game_sdk_proof.py`'s pointer lock) is
  attended. So the return applies during leases too.

The guard needs nothing from the owner. It reads the pointer, moves it and places the display only with calls
that need no Accessibility, Input Monitoring or Screen Recording grant: no event tap, no Accessibility API, no
screen capture, and no call that asks for access. If no such way exists to see the pointer arrive, the builder
stops and reports that; it does not add a prompt. While the pointer is on the owner's screens the guard costs
about nothing: under 1% of a processor, the bound the panel watch has. This replaces WP11's "no periodic
work" for the guard only; the host still does none. It is not the panel watch, which WP15 builds and which
looks for holds and windows every fifteen seconds; whether the two become one process is for WP15's builder to
propose.

What `keep` does not reach: a checkout from before WP19 starts no guard, so a boot in which only such checkouts
lease has an unguarded display until a current one leases; the checkout audit names them. An owner's window
sent to the shared display by a window manager or a keyboard shortcut stays there until the owner brings it
back.

**Proving it.** Every case of the guard is proved with the display list, the window list, the pointer and the
clock faked, so no test moves a real display or the real pointer. One live arm runs on whatever host is
running, stops none, and moves the owner's pointer once, for about a second, then puts it back.

### The display goes back to sleep when no run needs it (WP20 to WP22)

Owner, through the lead, 19 December 2026. The built-in display was lit for most of the night of 18 December.
The power log for 22:00 to 06:40 shows it on for 4.9 hours: 3.3 with something holding it (leases and scripts'
own `caffeinate -d` for 2.7 of them) and 1.6 with nothing holding it, because macOS restarts its ten-minute
display-sleep timer after every wake and every released hold, and the holds came a median of 16 seconds apart.
The owner's rule is unchanged: let the display sleep, and hold it only for work that needs it and only for
that run. What was asked for: the display goes back to sleep at once when nothing needs it and the owner is
away; a wake happens only for a run that needs a drawing window; overnight runs are grouped so the display
wakes less often; runs measure what they measured; the display is never put to sleep under an owner who is
using the Mac, or under a lease or a sitting; and no system setting changes.

WP18's outcome is `keep`, so a leased window still presents nothing while the panel sleeps, and a lease keeps
its hold. This section does not shorten any hold. It removes the lit time between and after holds, and makes
the wakes fewer.

**The display sleeper (WP20).** One small per-user process puts the display to sleep when all of these have
held, without a break, for the **sleep margin** (30 seconds):

1. The built-in panel is online and lit, and Screen Sharing is not connected.
2. Nothing holds the display: the system reports that no process prevents display idle sleep and that no user
   activity is declared. That one reading covers a lease's assertion, a sitting's hold, a display hold, a
   script's own `caffeinate`, a lease from an older checkout, and the owner's own film, call or presentation,
   with no list of names. It is the system's own state, not the presence of a row in the assertion list:
   on 18 December `coreaudiod` had kept display-sleep rows for six days while the display slept every night.
3. The owner is away: the last input from the owner's keyboard, trackpad or mouse is older than the
   **owner-away time**, which is macOS's own display-sleep time for the current power source (ten minutes
   today), read from the system on every pass and never written. With display sleep set to never, the sleeper
   never acts. A per-user setting may name another time.
4. The wake gate, below, is free.

Under rule 3 the sleeper never darkens a display that macOS itself would still keep lit for the owner. All it
removes is the restart of macOS's timer that a run's wake or release causes. The lead's words were "idle for a
few minutes"; a time shorter than the system's would darken the screen under an owner who is reading without
touching the Mac whenever builders are running, so the shorter time is the setting, not the default. It sleeps the display with the
call a person can make from a shell (`pmset displaysleepnow`): an action, with no setting written, no root and
no permission. It sleeps the display only; what keeps the Mac itself awake overnight is unchanged.

The reading for rule 3 must not move when a run wakes the panel, or every wake would look like the owner.
Measured while planning, with the display on: across a one-second declared user-activity wake, IOHIDSystem's
`HIDIdleTime` and CGEventSource's seconds since the last event both went on counting, in four of four samples.
Not measured: the same with the panel asleep. The builder measures that inside its first leased run and
records it; if a wake does move the reading there, the sleeper reads the owner's input from WindowServer's
input assertion, which names the owner's device, and the record says so.

The sleeper is built as the pointer guard is, and for the same reasons. It is a script of its own. Any lease
and the status command start it when none is running; one kernel lock admits one; it lasts until logout or its
stop command, whether or not the shared display is online. It holds no assertion, shows no window, and never
connects to or signals the display host or the pointer guard. A lease never waits on it or fails because of
it. Three more rules keep it harmless:

- It fails towards lit. On a pass where any reading cannot be taken, it does nothing, records the failure and
  goes on; macOS's own timer is then all that is left, as today.
- It does not fight. If the display is lit again within ten seconds of a sleep, with no input from the owner
  and nothing holding it, three times in ten minutes, the sleeper leaves the display alone until the owner's
  next input and records that.
- It costs about nothing: under 1% of a processor while the panel is lit and the owner away, and less otherwise.

The margin, the gather time below and the owner-away setting live in the sleeper's per-user state, beside the
display host's, for the lead to change; the running sleeper reads them on each pass. The status command prints
whether a sleeper is running, the numbers in force, and its last sleep or refusal with the reason. Each sleep
and each time it stands down is one line in a per-user log.

**The wake gate (WP20 and WP21).** One per-user kernel lock orders every wake and every sleep, so that no lease
starts into a panel that is going dark. A lease holds the gate from before it reads the panel's state until
its helper's assertion is active. The sleeper takes the gate, takes every reading of rules 1 to 3 again, makes
the sleep call and lets go. A sitting needs no gate: it declares user activity as it wakes the panel, which
restarts the margin, and its hold follows at once; `scripts/panel_sitting.py` is not changed for this.

**A lease wakes the panel itself, and leases that find it asleep start together (WP21).** Today a lease wakes
nothing, so each check script wakes the panel with its own `caffeinate -u -t 3` (174 times that night), before
its lease and outside any gate. From WP21:

- A lease that finds the built-in panel asleep wakes it once, inside the gate, with the short wake AGENTS.md
  gives, and starts its command only once the panel reports lit. If one wake does not light it, the lease
  cycles the display once as AGENTS.md describes and wakes again; if the panel is still dark, the lease ends
  before its command with exit 75 naming the panel, because a leased window would present nothing. A lease
  that finds the panel lit wakes nothing. This replaces WP10's "the tools never wake the display" for a
  lease's start and nowhere else.
- The wake is declared under Thrum's name by the lease's own tools, so the power log, WP14's `hold_sites` case
  and the panel watch tell it from a script's `caffeinate`. It belongs to the lease as the helper's assertion
  does.
- **Gathering.** With sleep coming at once, every run that arrives alone would wake the display: replaying the
  night of 18 December gives about 200 wakes with no margin and no gathering, against the 17 that happened
  while the display rarely slept. The margin already joins runs that follow each other closely (about 46
  wakes). Gathering joins the rest: a lease that has to wake the panel waits for the **gather time** (60
  seconds) counted from the first lease that asked, and every lease that asks meanwhile starts with it, on one
  wake. They start sooner when as many are waiting as the shared display has run areas, or when anything else
  lights the panel. A lease that finds the panel lit never waits. A lease's limit counts from its start, not
  from its asking, and a waiting lease that is interrupted, or whose launching run is gone, leaves without
  holding the others up. With the gather time set to 0 a lease wakes and starts at once.
- A nested lease, and a lease with Screen Sharing connected or no built-in panel online, neither wakes nor
  gathers.

The margin and the gather time trade lit time and wakes against waiting, and the owner gave no number. On the
replayed night, 30 and 60 seconds give about 35 wakes; a five-minute gather gives about 23 and holds each
first-waiting run for up to five minutes. They are settings so the lead can move them without a builder.

**The night report (WP20) and the night's record (WP22).** A report command reads the power log between two
times and gives: the time the display was on; how much of it something held the display, split into Thrum's
leases, sittings and display holds (by name), other tools such as `caffeinate`, the owner's input and other
apps; how many times the display turned on; and the time it was **lit with no cause** (on, with display sleep
not prevented and no user activity declared), as a total and as its longest stretch. A window **holds** when
its longest stretch lit with no cause is at most the sleep margin plus 30 seconds. On the night of 18 December
the report must say the opposite: 1.6 hours lit with no cause, the longest stretch over five minutes. A
tracked extract of that night is the report's test data; it keeps times, states and the class of each owner,
and no other app's name. WP22 runs the report over one whole night of ordinary building after WP14 has merged,
when every hold by a tracked script is a lease, a sitting or a display hold, and keeps the result as a record.

**What this does not reach.** The hours a leased run itself lights the display stay: 2.7 that night. Fewer or
shorter real-window runs at night, or a longer gather, are the only things that lower them. Until WP14's
sweep, a script's own wake comes before its lease, so that run is not gathered, and a script's own
`caffeinate -d` around a run that needed no window still lights the display for that run; the sleeper ends
both tails. A checkout from before WP20 takes no gate, so its lease can start in the instant of a sleep; the
margin covers the seconds between its script's wake and its lease, and the checkout audit names it. No sleeper
runs between a boot and its first lease or status command. With Screen Sharing connected the sleeper does
nothing.

**The lead's part.** The morning after WP20 has merged and the checkout audit names no checkout without a
sleeper, the lead runs the night report over that night, and again after WP21, and moves the margin and the
gather time if the figures call for it. The owner's done-when is that report saying the night holds; WP22
keeps one such night as a record once WP14 has merged.

**Files other work holds while WP20 and WP21 build.** Leave these as they are:

- `scripts/panel_sitting.py`, `scripts/panel_access.py`, the `attended` and `physical_panel` functions and the
  placement decision in `scripts/background_launch.py`, `scripts/background_launch.mjs`, `crates/thrum-app` and
  `tools/thrum-cli`: WP13's work is on an unmerged branch (`2042311a8`) and rewrites them.
- `scripts/pointer_guard.py` and its cases: WP19.2 is still open.
- `scripts/display_host.py`'s serving code: the running host is an older checkout's. Stop no host, and add
  only to the status command.
- Other modules' check scripts and their own `caffeinate` calls: WP14 sweeps them.

The sleeper is a script of its own, its cases are classes of their own, and `scripts/background_launch.py`
changes only where a lease starts and ends.

**Proving it.** Every case of the sleeper, the gate and the report is proved with the panel's state, the
system's assertion state, the owner's input, the clock, the wake and the sleep call faked, in a state folder
of the test's own, so no test wakes or sleeps a real display. The live arms pass in whichever state they find
the Mac and record which: with the owner at the Mac they show that nothing is put to sleep, and they never
sleep the display themselves; with the owner away they show the sleep and the gathered wake. One retained run
of each, taken with the owner away, is what a reviewer reads.

### The built-in panel is for panel sittings only (WP13 to WP16)

Owner's rule, restated by the lead on 13 December 2026: "unattended work never uses the built-in panel or holds
it awake; only attended qualification does." That day a Clouds builder measured frame cost with its own bench
script, which set `THRUM_BACKGROUND=0` and ran the game under `caffeinate -d -u`. Game windows took over the
owner's screen, and the display host granted no lease from 03:12Z to 11:09Z while builders ran captures and cost
runs. Nothing was broken: WP6 made `THRUM_BACKGROUND=0` an "explicit attended override" that any process may
set, and nothing has ever stood between a script and `caffeinate`. The builder had a reason too. The repository's
own cost capture (`scripts/showcase_cost_capture.py`) measures on the built-in panel, and nothing says whether a
figure taken any other way can be trusted, so a builder who wants a cost comparison has no unattended route.

From here on, "a role run" means any process started, at any depth, by a session the orchestrate script started
with a role (`ORCHESTRATE_ROLE` is set: build, review or plan). The lead's session and the owner's own shell
have no role. The rule is kept by four things, each of which covers what the one before cannot.

**1. A panel sitting is the only way a role run reaches the built-in panel.** A **panel sitting** is one bounded,
recorded, attended run on the built-in panel, opened through `scripts/panel_sitting.py`, which exists and keeps
its panel checks. What changes:

- A sitting has a per-user record outside any checkout, beside the display host's: who opened it, what for, its
  command, when it started and its limit. One sitting is open at a time; a second is refused (exit 75) naming
  the first.
- A sitting ends as a lease does: when its command exits, when its limit passes (30 minutes by default, two
  hours at most, fixed when it opens) or when the run that opened it is gone. On any end its command's processes
  are stopped and its hold is released.
- The sitting itself wakes the panel and holds the display awake, for its own life and no longer. Its command
  takes no hold of its own.
- A sitting may ask for the quiet window, as every sitting does today, or not: a function proof such as a
  full-screen transition or foreground input needs the panel but not a quiet machine, and must not pause the
  other builders.
- **Who may open one.** A session with no role opens a sitting directly; that is the lead or the owner meaning
  it. A role run opens one only inside a **sitting grant**: a recorded, bounded permission (what it is for, and
  for how long, two hours at most) that only a session with no role can give. The role is read from the caller
  and from every ancestor process whose environment can be read, so clearing the variable in a child shell
  changes nothing. With no grant, the refusal (exit 75, before any lock or window) tells the builder to end
  `BLOCKED needs_access` naming the sitting it needs. A grant ends when its time passes or the lead withdraws it;
  it admits one sitting at a time, and it is not a sitting: nothing is woken or held while no sitting is open.
- Every sitting and every grant, refused ones included, is a line in a per-user log that the status command
  prints, so the lead can see each use of the panel and who asked for it.

**2. Every place that decides where a window goes asks the same question.** In a role run:

| The run asks for | Outcome |
| --- | --- |
| An unattended window with a leased run area | As today. |
| An unattended window with no lease (no selector, a display index or another display's name) | Refused before any window opens, naming `scripts/background_launch.py` and the off-screen routes. Today this opens behind the owner's windows on the primary screen. |
| An attended window (`THRUM_BACKGROUND=0`, or the built-in panel required) inside a live sitting | As today. |
| An attended window with no live sitting | Refused before any window opens, naming the lease for a run that needs a real window, the off-screen routes for one that does not, and the sitting for panel work. |

The decision reads the asker's own environment, which a role run inherits, and the sitting's record. It reads no
other process's environment, arguments or parentage, so that an engine crate carries no process inspection. A
child whose role was cleared on purpose passes the decision and is left to the watch. The sitting process holds
a lock on its record from its admission to its end, one the system releases if that process dies, and gives its
command, through the environment, a reference that no other run is given and that the record can recognise. A
live sitting is one whose record is open, whose limit has not passed and whose lock is still held, and an asker
is inside it when it presents that sitting's reference. So a run that was not started by the sitting has no
reference to present, and a reference to a sitting that has ended, or whose process died without closing its
record, or a made-up one, is refused. A bundle started through LaunchServices inherits nothing, which is why
the reference is a value that can be passed to it and not the asker's place in the process tree. Outside a role run nothing changes: the owner's `thrum run`,
a playtest and a game built by an outside SDK user open an ordinary window as they do now, and no SDK behaviour
depends on a sitting.

The question is asked in one place per language and nowhere else: `thrum-app`'s placement decision, which every
native window in the workspace goes through; `thrum-cli`'s choice between a headless and a headed browser;
`background_launch.py`'s `attended` and `physical_panel` for Python tools; `background_launch.mjs` for the
browser drivers; and the Swift input helpers. A tool that tests `THRUM_BACKGROUND` itself is moved onto one of
these. The proving ground's helper bundles reach the same decision through `thrum-app`, and a bundle started
through LaunchServices is given the role and the sitting reference explicitly, as the lease variables are today.

**3. Nothing but a lease or a sitting keeps the display awake.** A leased window presents nothing once the panel
sleeps (WP9's measurement), so a lease keeps its bounded display-sleep assertion. That is the one hold an
unattended run has. Today more than thirty places in `scripts/` and in the games repository's `v1-game/scripts/` take
their own, most by wrapping a command in `caffeinate -d`, some through `awake_display()`. From WP14:

- A lease wakes a sleeping panel itself as it starts, since
  [WP21](#the-display-goes-back-to-sleep-when-no-run-needs-it-wp20-to-wp22), so no caller does.
- A run that needs the display awake but opens no window, if the sweep below finds one, takes a **display hold**
  through `background_launch.py`: the lease's limit, watchdog and ends, with no run area and no use of the
  display host. It starts as a lease does, through the wake gate, waking a sleeping panel and gathering, and
  its assertion carries Thrum's name.
- Each of those places is classified in a tracked record under `tests/fixtures/platform-runtime-mac/`, as WP9
  classified the lease sites: it runs inside a lease and its own hold goes; it is attended and runs in a
  sitting, whose hold replaces its own; or it is neither, and its hold goes after its command has passed once
  with the panel asleep. A place whose proof fails only with the panel asleep takes the display hold. A CPU test
  fails when a tracked script takes a display-sleep or user-activity assertion (through `caffeinate`, `pmset` or
  the IOKit power API) anywhere but the helper, the sitting and the short wake inside them, and when the record
  lists a place that is gone.
- How each outcome is proved. A place that is leased, needs no hold or takes the display hold has its own
  command run once after the change, and keeps every assertion. An attended place (today the panel arms of
  `scripts/apple_presentation.py`, `scripts/apple_output_scale_proof.py`, `scripts/apple_paired_proof.py`,
  `scripts/showcase_cost_capture.py` and `scripts/game_sdk_proof.py`, among others) can run only in a sitting
  after WP13, and several are long qualifications, so WP14 does not run them and asks for no grant. Its change
  there is only the removal of the place's own wake and hold, which a reviewer reads; the record names the call
  to `attended` or `physical_panel` by which the place reaches the panel, and the CPU test fails if the call is
  missing. That a sitting's own wake and hold serve a window on the panel is WP13's to prove (its faked case for
  the hold and its one granted run). Each attended command's first run after WP14 is its owning module's next
  sitting.
- The same record lists each tracked script that can open a window off the shared display in a role run (today
  `scripts/game_ui_status.py` falls back to the built-in panel when it has no lease), and each either leases or
  is attended and needs a sitting.
- The checkout audit names a checkout whose tracked scripts still take a hold of their own, so the lead can
  bring it to `main` before the watch below ends anything.

**4. The panel watch finds what gets past, and ends it.** The first two rest on a variable a process inherits,
and the third reaches only tracked scripts. A script a builder writes in `tmp/`, a bare `caffeinate -d`, or a
window from code that is not Thrum's meets none of them. The **panel watch** observes the outcome instead of the
request. It is one small per-user process, separate from the display host, so that a fault in it can never cost
a display creation. Any lease, sitting or status command starts it when none is running; it belongs to no run
and lasts until logout or its stop command. About every fifteen seconds it reads two things macOS reports
without any permission: which processes hold a display-sleep or user-activity assertion, and which processes
have a window on a display other than the shared one. A **finding** is either of those owned by a role run and
not by a live lease's helper, a lease's own wake or a live sitting. The display sleeper (WP20) reads the same
assertion state; whether the watch shares its process is for WP15's builder to propose.

- Attribution. On this Mac another process's environment can be read unless it is a platform binary: `python3`
  shows its variables, `/usr/bin/caffeinate` and `/bin/sleep` show none (measured 13 December). So the watch
  reads the role from the process itself, its ancestors and its descendants, and a finding needs one of them to
  show a role. A process with no role anywhere in that family is never a finding: the owner's apps, the owner's
  own game run and the lead are left alone.
- A finding is recorded once, with the process, its command line, its family, its working directory and what it
  held or where its window was, in the per-user log the status command prints.
- The watch has two modes, set per user by a session with no role. In **report** mode it records. In **end**
  mode it also stops the process that owns the hold or the window (`SIGTERM`, then `SIGKILL`) and records that
  it did. Ending a `caffeinate` releases the hold and leaves the command it wrapped running. It starts in report
  mode.
- The watch holds no assertion, opens no window, creates no display and never touches the display host.

**What is checked before the rule is relied on.** The lead turns end mode on, and tells the owner the rule
holds, only when all four are true:

1. WP13's live replay of the incident passes: from a role run, the bench's own sequence opens no window on the
   built-in panel, and the ordinary routes beside it still work.
2. WP14's sweep reran every leased or unheld command it changed, and none lost an assertion; each attended
   place lost only its own wake and hold.
3. The checkout audit names no checkout that predates WP14, so no builder's tracked script is ended for a hold
   it was written with.
4. The watch has run in report mode through at least one night of ordinary building, and the lead has read
   every finding. Each is either a real breach or a fault in attribution that is fixed and tested before end
   mode. A night with builders running and no finding at all is checked against the log of leases, to show the
   watch was running.

**A cost comparison needs no panel, if the measurement agrees.** Until a builder has a trusted unattended
route for the measurement that caused the incident, every cost comparison waits for a grant. WP16 measures once,
in one sitting, the same two builds of the proving ground (one with a known extra cost) three ways: on the
built-in panel, in a leased run area, and off-screen. The record under `tests/fixtures/platform-runtime-mac/`
gives each route's GPU and CPU frame cost for each build, with its spread within the run, so a reader can tell
a route that agrees from one that agreed by chance. An unattended route is **trusted for comparison** when
it orders the two builds as the panel does and its difference between them is within a quarter of the panel's.
`docs/CAPTURE.md` then names the trusted route, or says there is none and that a cost comparison takes a
sitting. Absolute cost on the panel, cadence and smoothness stay sitting work either way. What other modules'
items and tools do with the result is for their planners.

**What this does not reach.** A process started through LaunchServices with no variables passed (`open` on an
app bundle, a double click) has no role and no family, so neither the decision nor the watch can tell an
agent's from the owner's. A role run that forges a sitting record by hand, copies a live sitting's reference out of another run's
environment, or clears the role in a process whose whole family then exits, is not stopped; it is a deliberate act where the old flag was an offered option, and
the sitting log and the watch's record make the first of these visible. With no watch running, between a boot
and its first lease, sitting or status command, nothing observes. The lease's own hold still lights the panel
for up to its limit; WP9 measured that a window cannot present without it.

**Proving it.** Every case of the sitting, the grant, the decision and the watch is proved with the panel, the
window list, the assertion list and other processes' environments faked, in a state folder of the test's own.
The live arms create no display beyond what a lease already does, and count the boot's creations as every arm
has since WP11. Only WP16's measurement and one arm of WP13 use the built-in panel, both in a sitting.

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

## The window's frame rate on a busy Mac (WP23)

River Gun, a game on Thrum, ran at about 5 fps beside compilers. Its render thread was at macOS's default class, the
class compilers run at. When every core is wanted macOS lowers the priority of default-class threads the longer
they run, so a costly frame waits behind the compilers. Planning reproduced it
([measurements and sources](../../../.orchestrate/evidence/PLATFORM-RUNTIME-MAC/WP23-planning/README.md)): under 28 spinning
threads, 8 ms of work due each 60 Hz frame was done 19.7 ms after it was due at the median and 194 ms at the 95th percentile. At user-interactive
it was 9.2 and 10.0 ms. Off-screen capture already asks for that class, and the window never does.

**The frame threads.** A **frame thread** is one the next picture or tick waits on:

| Thread | Starts at | While a visible, attended window is open |
|---|---|---|
| Main (AppKit events, display link, sending each frame) | user-interactive, from macOS | left alone |
| Render (`thrum-render`, or the game's name for it) | default | user-interactive |
| World (`thrum-world`), whose tick the picture shows | default | user-interactive |
| Query workers (`thrum query N`), which a tick shares its work with and waits for | default | user-interactive |

A new thread doesn't inherit its creator's class, and a thread that waits on a condition variable lends no priority
to the one it waits for. So raising the render thread alone would leave late ticks. Every other thread keeps the class
it has: extent preparation (the old picture keeps drawing meanwhile), file watching, stores, capture writers, the network,
sound (macOS runs the audio callback itself) and Metal's own. The iPhone, headless worlds and off-screen runs do not change.

**How a class is set.** The window publishes one process-wide choice, raised or not. Each frame thread compares it with
what it last applied as it starts a frame, a tick or a share of a query, and sets only its own class, through the call
`offscreen/thread_policy.rs` already wraps. A process where no window publishes a choice makes no such call. The state sits
low enough for `thrum-core`'s threads to read it, with no new dependency on the app. A refused call is reported once and the
game goes on. Applying an unchanged choice costs one atomic read.

**When it is raised.**

| Window | Render, world and query threads |
|---|---|
| Attended, and any of it visible, in front or not | user-interactive |
| Attended, but wholly covered, minimised or hidden | the class they started at, from the next frame or tick, and raised again before the first frame after it shows |
| Changing between window and full screen | unchanged through the change |
| Unattended ([WP6](#background-windows-for-automated-runs-wp6)'s decision), visible or not | never touched |

A visible window behind the app in use stays raised because its owner can still see it, and macOS already puts the
frontmost app's user-interactive threads just above every other app's. An unattended window stays as it is today, so an
agent's window takes nothing more from the owner's work. Builds are not touched either: this package neither raises nor lowers them.

**What others do.** Apple names the main and render threads as a game's critical ones. Godot gives every thread it creates a class,
with user-interactive as its high priority. Chromium runs presentation threads at user-interactive. Ghostty raises its renderer
thread and lowers it when its window is covered, which is the shape taken here. SDL uses round-robin scheduling for high priority.
Unity's and Unreal's choices are not public. Round-robin is left out: it gives up quality of service for good, so
the thread could not be lowered again, and it can starve everything else. User-initiated held as well as user-interactive under a
default-class load, but many of the owner's apps run threads there, and a frame thread would compete with them.

**Proving it on a Mac that is always busy.** The proof brings its own load and its own frame, and compares the two choices
in one run, so other builders' work falls on both alike:

- The load is one process of default-class spinning threads, two for each logical core. That fills the Mac even when it is
  otherwise idle. It ends with the check, or if the check dies.
- The frame is a fixed 8 ms of processor time on the render thread, with a light scene, because the harm grows with the
  frame's cost: at 1 ms it barely shows.
- The figure is **wait**: a frame's fixed work in wall time less its processor time. It excludes the GPU and the scene.
- The unraised arm is the control. If it doesn't suffer, the run says nothing and exits 75.

Three traps. A process with no app role gets no benefit from a raised class, so an ordinary test
can check the class asked for but never the gain. Joining a thread lends it the caller's priority and hides the fault. And a
leased window is unattended, so the live arm needs a launch setting that makes the window count as attended. The window's report
names that setting when it is used, and only the check uses it.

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
