# The Mac window

The Mac shell opens a game in an AppKit window and keeps it running: it turns display callbacks into frames, delivers
keys, mouse and focus, follows resizing and full screen, reloads settings from disk, and rebuilds the graphics device
when macOS takes it away. A game implements [`Game`](../../../crates/thrum-app/src/game.rs) and calls
`thrum_app::run_until_closed`; `thrum::run` does that for an SDK game (`crates/thrum/src/game/play/mac.rs`). The aim
is a window that never makes the player wait: a slow frame costs that frame, never the game's time, its input or the
window's own response.

Read this before changing `crates/thrum-app/src/app.rs` or `crates/thrum-app/src/app/`. Paths without a folder below
are inside `crates/thrum-app/src/app/`. [HOST](../HOST/DESIGN.md) owns how a device is opened and the contract between
a game and its shells. [APPLE-PRESENTATION](../APPLE-PRESENTATION/DESIGN.md) owns reconstruction, extended brightness,
the quality governor, output scale and frame rate as policy. This page owns the window that carries them.

## Shape

| Thread | What it owns | Where |
|---|---|---|
| Main | The winit event loop, the window, the game's controls and edits, the display link, pause intent, when to recover | `../app.rs`, `window_input.rs`, `recovery.rs` |
| Render owner | The device, the surface and its configuration, the renderer, every acquire, submit and present | `render_actor.rs` |
| World lane | The game's world and its ticks, when the game gives the world a thread | `thrum_core::sim` |
| Query workers | Shares of large world queries | `thrum_core::sim` |
| File watch | Reading watched files | `../file_watch.rs` |

**Only a game that starts its own lane has one**, as `examples/v1-game` does. Every SDK game and every scene opened with
`thrum_app::sky::run` steps its world on the render owner (`Prepared::inline`, `../inline_lifecycle.rs`). For those,
anything that holds the render owner holds the game too, and a tick runs only when main sends a frame.

Main and the render owner talk through one request slot and one reply slot, `thrum_render::frame::FrameWorker`. Main
sends no second job while one is out, so there is no queue to grow and no stale frame to catch up on. A reply wakes main
with a user event. An ordinary close lets the last frame and the GPU finish first (`App::finish`): a stuck GPU call can
hold the process for 10 s and then 15 s more. Only after that, or on an error, is the worker left behind after 100 ms.

Each state has one writer. What crosses threads outside the slots is mostly single atomics: the surface generation, the
display headroom, the device's lost flag, and whether anybody can see the window. The refresh account
(`refresh_account.rs`) is behind a short lock. It counts which display intervals got a picture and, at a fixed rate,
says whether this one already has.

## One frame

1. The view's `CADisplayLink` calls back on main with the time the picture will be shown. The callback only posts that
   time (`display_link.rs`). Main keeps the newest target and forgets older ones.
2. Main takes the game's edits and sends one frame request (`draw_ready` in `../app.rs`).
3. The render owner applies the edits, checks that the device and surface are still the ones the request meant, and lets
   the extent and output policy act.
4. If both frame slots are busy it waits for one, up to the time left before the target less a 3 ms encode reserve
   (`slot_wait_budget`). A scene under the quality governor also needs room for its timing report: two frames rendering
   and three reports outstanding are the limits (`NumberedFrameAdmission` in `thrum-render`).
5. It **advances the world first, then decides** whether this target can still be drawn (`admit_window_view`).
6. It encodes the scene, checks the surface generation, and only then asks for a drawable. It checks the device and the
   surface generation again, submits, and presents.
7. The reply carries why a frame was or wasn't shown (`SurfaceStatus`), finished GPU timings, and the game's readback.
   Main observes the world and updates pause.

## Decisions that bind

**The world advances even when the picture is refused.** Every refusal goes through `advance().skip()`. Game time must
not depend on whether a drawable was free. Returning early is simpler, but the game would slow down whenever the display
fell behind.

**The drawable is acquired last, on the render owner.** Metal can block while it hands one out, so main never asks. By
then the world has advanced and the frame is encoded, so a wait or a refusal costs only the picture. An earlier shell
had a separate acquisition worker. It went when one thread took the surface, the submit and the present, because a
drawable can then be checked against the current surface with no hand-over.

**The display link belongs to the view**, so it follows the window between displays. A timer can't know when a display
wants its next picture. The link keeps calling while the window is covered, so a callback doesn't mean anybody can see.

**The newest target wins.** An old target drawn late shows the wrong moment and delays the next picture. A refusal
retires only its own target (`retire_display_target`), so a newer one that arrived meanwhile still draws.

**Surface work is stamped with a generation.** Occlusion changes, device loss, closing and a manual retry each raise
`surface_generation`. Work prepared for an older number is dropped before it can present. A full-screen animation
reports false occlusion, so occlusion during a mode change does not raise it.

**A resize draws at the old size until the new one is ready.** `ExtentTransition` builds the new size beside the old
one. Rebuilding in place would stop the picture for as long as the build takes, all through a drag. A 2D scene does hold
its last picture meanwhile, because its pixels must match the window's (`matches_grid` in `render_actor.rs`).

**A mode change publishes one new output size.** Between AppKit's "will" and "did" notices, `ModeChange` in
`output_scale.rs` holds the old request, for at most 3 s. Following the animation would rebuild the renderer at sizes
nobody asked for.

**The shell reads the environment once.** `background::LaunchOptions` takes the launch variables at the start of `run`;
nothing consults them mid-run. Tests pass a list instead of changing the process.

**A reply older than an edit is not shown to the panel.** `edit_flow.rs` skips the readback of any frame requested
before the latest edit. Observing it would make a slider jump back under the player's hand.

## Rate and resolution

`FrameRateRequest::resolve` in `display_link.rs` chooses the rate: the panel's own, in a window and full screen, and half
of it when the governor finds that a fast panel cannot be kept up with ([the
policy](../APPLE-PRESENTATION/DESIGN.md#full-screen-runs-at-the-panels-own-rate)).
`Config::mac_frame_rate` forces a fixed 60, or the panel's full rate. At any fixed rate, which includes all of full screen, the owner
refuses a target that has passed or an interval already served, so one refresh never gets two pictures.

A 3D game at full screen on a panel faster than 60 Hz takes its output scale from
`DeviceCapabilities::mac_fullscreen_output_scale`, which is native, until [the governor finds the graphics chip too
slow](../APPLE-PRESENTATION/DESIGN.md#full-screen-runs-at-the-panels-own-rate). 2D is always native, because a sprite scene has one output pixel for each backing pixel.
`Config::mac_output_scale` forces a scale.

Extended brightness is on only when `Game::supports_edr` says so, which no SDK game does. `display.rs` samples
the headroom on main and leaves it in one atomic.

## Frame threads

The render, world and query threads run at macOS's user-interactive class while an attended window is visible, and drop
back when it is covered or minimised (`frame_class.rs`). macOS starts threads at the class compilers run at. With 28
spinning threads beside it (M3 Max, December 2026), 8 ms of work each 60 Hz frame finished in 19.7 ms at the median and
194 ms at the 95th percentile. At user-interactive the figures were 9.2 ms and 10.0 ms.

- **A thread can set only its own class.** So each one calls the `before_frame_work` hook when it starts a frame, tick
  or query share. The hook lives in `thrum-core`, which knows nothing about windows.
- **Raise all of them or none.** A thread waiting on a condition variable lends its class to nobody. A raised render
  owner still waits for a slow world.
- **Unattended windows never raise.** They would take time from the owner's work and from other builders.
- **Tests check the class that was asked for, not the speed.** A process with no app role gains nothing from the class,
  so a bare test binary can't show the effect.

## Losing the graphics device

macOS can take the device away at any moment, after a GPU fault for example. The last picture holds until recovery ends.
A world on its own lane plays on meanwhile. **An inline world, so every SDK game, stands still**, because main sends no
frame until the device is back. Its clock then catches up a gap of up to 32 ticks and drops a longer one as an overload,
so the game goes on from about where it stopped.

`recovery.rs` holds the state: ready, queued, working, failed. Losing the active device queues one attempt by itself. A
failed attempt waits for the player's `R`, and the window title says so. Generation numbers only go up, and a
candidate lost while it was being prepared counts as a failure.

`RenderActor::recover` opens a new device from the same `DeviceRecipe`, prepares the renderer beside the old one, fits
it to the current window, configures the surface, and only then publishes. A frame already encoded for the dead device
is abandoned without touching its queue.

What must stay true:

- **Only GPU loss is recoverable.** A world, scene or edit error ends the run, even when a loss happens at the same
  time. Recovering would hide the bug.
- **Edits taken while the device was down are replayed.** `Game::replay` rebuilds them after recovery.
- **The first configure after a loss may be refused**, because the layer still holds a dead drawable.
  `retry_surface_configuration` tries exactly once more.
- **A refused surface is not a lost device.** The title then says the surface is unavailable, and `R` retries only the
  configuration.

The `live-shaders` feature uses the same path: a changed engine shader destroys the device and recovers. That keeps one
way to rebuild a renderer. Tests are `recovery/tests.rs` and `render_actor/tests.rs`.

## Input, focus and pause

`window_input.rs` gives each key to the first taker: `R` when something needs a retry, `Game::shortcut_key`, the
interface, `P` for pause, `L` to reload settings, then the game. `P` is taken only when the world has its own lane. An
interface that takes input gets every key, so neither shortcut works there. A game that wants `L` claims it in
`shortcut_key`; the SDK doesn't, so an SDK game with no interface never sees `L` on the Mac.

Losing focus releases the pointer and tells the game to let go of everything held: `focus_lost`, or the event
`Interrupted` when an interface takes input. A new input path must handle both. The pointer is captured only for a
focused, attended window. `raw_mouse.rs` reads the unaccelerated movement fields and falls back to accelerated movement
where macOS leaves them empty, as it does over remote desktop. The `gamepad` feature reads the first connected extended
gamepad and plays rumble on it (`../gamepad.rs`).

`reconcile_pause` in `../app.rs` consumes the last lifecycle reply, then reads the world's health, then sends the next
request. Only the world's latest state may decide: an old report can outlive a recovery, and a new overload can follow a
resume that worked. An overloaded world drains its accepted ticks and resumes by itself (`WorldLifecyclePolicy` in
`thrum-core`).

## Reloading settings

`../file_watch.rs` checks the watched files every 100 ms (50 ms with `live-shaders`) and reports a change once the bytes
have held for one check. A file missing for up to 500 ms is taken for an editor replacing it. Polling won over a
platform watcher because saves in place, saves by rename, symlinks and files missing at the start then need no special
cases. A save and the `L` key run the same reload, and a change to parameters alone never reloads the game's content.

## Starting and ending a run

- `run_until_closed` is for games. It says nothing unless `THRUM_REPORT=1`.
- `run` is the same window with a report printed at the end.
- `THRUM_FRAMES` (or the name in `Config::frames_variable`) ends either after that many presented frames, 100,000 at
  most. Unset, both run until the window closes. A bounded run also has a deadline: 30 s,
  or 10 s plus 10 ms a frame if that is longer. A window that never draws then ends with a reason.
- The other entry points in `../app.rs` drive scripted measurements, with their code in `qualification.rs`,
  `qualification/transition.rs` and `interface_script.rs`. The render owner calls them through optional observers. No
  game needs them.

The engine sees display callbacks and its own present calls. It never sees when the glass changed. The presented-time
witness, `scripts/mac_m2_presented.py`, reads that from Instruments' `ca-client-presented-handler` rows. Never report a
callback time as a presented time.

`../offscreen.rs` runs the same game, world lane and renderer into a texture with no window. It proves nothing about
AppKit, the compositor or the display.

## Background windows for automated runs

Agents run games all day on the owner's Mac. Their windows must draw for real without taking the screen, the keyboard or
the pointer. `background.rs` handles the window. It is unattended when `THRUM_BACKGROUND=1`, or when `ORCHESTRATE_ROLE`
is `build` or `review` and the variable is unset. Such a window:

- has no Dock icon, never becomes active, ignores the mouse, sits below every other window and can't enter full screen;
- opens on the display `THRUM_DISPLAY` names, and fails before showing anything if that is unknown or ambiguous.
  **With the variable unset it opens on the main screen**, behind the owner's windows, where it may draw nothing;
- needs a run area on the shared display; the area travels inside `THRUM_DISPLAY`, so launchers that forward that
  variable already carry it;
- checks which display AppKit really put it on.

Such a run can't measure the built-in panel or full screen, and those measurements refuse to start.

### Why there is a shared virtual display

The scripts lend each run a quarter of one virtual display.
[CAPTURE](../../CAPTURE.md#shared-virtual-display-pointer-guard-and-display-sleeper) says how to use them. The simpler
arrangements were tried first:

- **A window behind the owner's windows on the built-in panel.** macOS marks a covered window as not visible and it
  presents nothing: no frames from about 2,600 callbacks in 22 s (M3 Max, 18 December 2026;
  `scripts/covered_window.py`, `tests/fixtures/platform-runtime-mac/covered-window-measurement.json`).
- **A new display for each run.** macOS remembers every display identity for ever. Hundreds of them made display queries
  hang. A pool of six identities hung them again when three displays were created at once. Hence one fixed identity, and
  one process that may create it.
- **Removing the display when idle.** Each creation leaves WindowServer polling the colour service until it restarts.
  After 33 creations in one boot the Mac hung. Hence one display that stays until logout, five creations a boot, and a
  refusal when the colour service is already busy. The threshold of 1.39 requests a second sits between 0.59 for a
  healthy creation and 9.65 for a hung machine (`tests/fixtures/platform-runtime-mac/colorsync-readings.json`).
- **Letting the panel sleep during a lease.** The leased window presented nothing (M3 Max, 12 December 2026;
  `lease-sleep-measurement.json` beside it). So a lease holds the display awake, and ends after 30 minutes at most:
  when only its launcher's death ended it, one lasted 36 hours.

A lease that can't start exits with 75 and names the reason. After a spent budget or a busy colour service only a
restart helps, so don't retry. Exit 75 also means that all four areas stayed busy for five minutes. A leased window
reconnects its display link once if it hears nothing in its first second (`FirstSubmission` in `display_link.rs`),
because a link made while the display is settling can stay silent.

## Known limits

- One window, one display link, one game in each process.
- The panel's refresh rate is watched while the window stays put only for games that support extended brightness
  (`observes_display` in `display_link.rs`). Others notice when the window next moves or changes size.
- A role run can still open an attended window by setting `THRUM_BACKGROUND=0`. No code refuses it.
- Windows on another Space, behind a full-screen app or under Mission Control have not been measured.
