# Hosting a game: the device, the shells and the sky kit

This module is everything between a game and the platform it runs on. It opens the graphics device, runs one game type in a
Mac window, on a web page or off-screen, and gives a new scene its controls, its reload and its profiler. A game maker meets
it as "the same scene opens everywhere, says what went wrong and can be tuned while it runs".

Paths are inside `crates/thrum-app/src/` unless they start with `crates/`. The window's own rules are in
[PLATFORM-RUNTIME-MAC](../PLATFORM-RUNTIME-MAC/DESIGN.md), the page's in [PLATFORM-RUNTIME-WEB](../PLATFORM-RUNTIME-WEB/DESIGN.md)
and the phone's in [PLATFORM-RUNTIME-IOS](../PLATFORM-RUNTIME-IOS/DESIGN.md). [Engine scenes](../../ENGINE-SCENES.md)
teaches the kit.

## The shape

| Part | What it does | Where |
|---|---|---|
| `DeviceRecipe` | Opens every device: adapter, features, limits, fault watch | `crates/thrum-render/src/capabilities/device.rs` |
| `Game` | What a game implements to be hosted | `game.rs` |
| Three hosts of a `Game` | The window, the page and `Offscreen<G>` | `app.rs`, `web/page.rs`, `offscreen.rs` |
| `WorldLifecyclePolicy` | Pause, overload and resume | `crates/thrum-core/src/sim/world_lifecycle.rs` |
| `surface_action` | What a surface result means: draw, skip or reconfigure | `surface.rs` |
| `FrameRequest`, `FrameReply` | One frame asked of a render owner, and its answer | `frame.rs` |
| `SkyGame` | A `Game` made from a camera, a look and a list of contributions | `sky.rs`, `sky/` |
| `Controls` | Typed settings with a panel on the Mac and on the page | `crates/thrum-controls/` |
| The profiler | Rows of frame costs, in the same panel | `profile.rs`, `profile/` |

The iPhone shell shares the device recipe, the lifecycle policy, the surface rule and the frame types. It has a contract of
its own, `MobileGame` (`ios/game.rs`), because UIKit owns its loop.

### How a frame passes through a `Game`

1. `prepare` builds the scene and the world once, on the first device. After a lost device the game's `replay` gives the
   whole state of the picture again, so a game must keep what it has asked for.
2. The host takes the game's edits (`take_edits`, `frame_edits`) on the main thread and hands them to the render owner,
   which calls `apply`.
3. The world steps, the frame is drawn, and `readback` collects what the game wants to see of it.
4. `observe` gives that back to the game on the main thread. An answer older than the latest edit is dropped, so it cannot
   undo the edit. `observe_frame` gives the game the finished timings.

`prepare` may return a world that the render owner steps itself (`Prepared::inline`). Every SDK game and every `SkyGame` does.
`examples/v1-game` runs its world on a thread of its own.

### Who owns each kind of state

| State | Owner |
|---|---|
| Device, first loss and first error | `DeviceWatch`, one for each device |
| Whether time is running | `WorldLifecyclePolicy`, called by each shell |
| The value of a control | `Controls`. The panel, the page and the game read it and keep no copy |
| Timings | the frame host in `thrum-render`. The profiler only shows them |
| The look, and what became of it | `Look` in `thrum-render`, and `FrameHost::resolved_look` |

## Decisions that bind

### One recipe opens every device

Each shell once asked for its own features and limits. The iPhone then had no compressed textures and no sea, and one GPU
error closed the Mac window but not the phone's. The rule `device-request` in `scripts/shape_matchers.py` now refuses a device
request anywhere else.

- **`Native` asks for the adapter's own limits and every timing and content feature it offers. `Portable` asks for WebGPU's
  default limits.** A page uses `Page`, which is `Portable` with as many images and buffers for a shader stage as the browser
  offers. A light step that has only WebGPU's 16 gives up the bounce of near surfaces first and then its reflections
  (`fit_lights`). A game may add compressed textures. If the browser refuses them, the device is opened once more without them.
- **Ray queries and mesh shaders are in neither profile.** A game names them in `Game::hardware_requests`, and only the Mac
  window and headless Mac devices ask for them. An effect that needs one falls back if nobody asked.
- **A `DeviceRestriction` may lower a profile and never raise it.** That is how a test proves an effect refuses a small device.
  A shell uses one only for a deliberate fault or to open a replacement device with fewer features.
- **A GPU error is recorded and the game lives.** wgpu's own default is to abort. `DeviceWatch` keeps the first loss and the
  first uncaptured error. When a command buffer fails after it was submitted, the Mac and iPhone shells treat the device as
  lost and open another.

### Time belongs to one policy

Whether a pause or an overload loses time is a rule about the world, so it is in `thrum-core` and has no platform in it. An
overload counts once however long it lasts. Work already accepted drains before a resume. Four copies of this used to
disagree.

A shell that steps the world inline may stop after a slice of real time and finish the due ticks on a later callback
(`ClockedWorld::with_tick_work_slice`). **A fixed capture must clear the slice** (`clear_tick_work_slice`). Otherwise a slow
machine records a different tick for the same picture.

### One contract for every host

A scene's source is the same file on the Mac, in Chrome and off-screen. A separate web starter lost, because every scene
would then be written twice. `examples/starter` has no code for one target.

**A wrapper round another `Game` must forward every method.** Many have defaults, so a forgotten one compiles and does
nothing. Forgetting `hardware_requests` or `prefer_apple_tile_with` silently turns ray effects off.

`Offscreen<G>` draws into a texture. It shows what the game draws and proves nothing about windows, display timing or
colour on a panel.

### The tools reach a scene through one link

`link::serve` answers `thrum mcp` for any `LinkedScene` drawing into an `Offscreen<G>`, in the messages an SDK game already
speaks (`crates/thrum-link` holds the framing, the picture's encoding and the cost report that both share). A scene that asks for
its window instead is refused when the tools started it, so an agent's run can never open one. Only the `dev-link` feature
builds the link, and no scene selects that feature itself.

The clock is held until a request moves it. **A picture first draws until what builds up over frames has settled**, or it
would show a half-lit scene and blame the setting that was just changed. The frame that a picture shows is the frame its costs
describe, so a picture that steps draws the settling frames before the last tick.

**A request that shows the scene takes every save first.** A held scene draws nothing in between, so a watcher would only make
"the next picture" a race. `thrum mcp` cooks the assets when it is asked for a picture and names the generation it published,
and the scene draws until it shows that generation or refuses it. It also reads its parameters, its own files and the engine's
shaders then, and waits for what became of each. New content, a new shader or a new device starts the settling again. A refused
save does not refuse the picture, which would hide the last good one: it is named in the reply, and stands there until the file
is right. The store is locked only while it is cooked, so two tools can open one scene.

A pixel is explained by drawing the scene again without one part at a time. The scene is prepared again for each part and
once more at the end, and that last reading is what the parts are compared with, because it settled as they did. Nothing is
drawn until the scene has its own materials back (`contribution_restored`): on a busy Mac the plain one that stands in for
them moved three readings in a row by 5 percent. Each frame samples the pixel at one of 32 positions, which moves an edge or
a shaded corner by several percent, so a reading averages one full sequence: eight frames named effects that were not there,
and in a different direction each time. What still moves between readings of the whole picture is the noise. An effect under
three times that is `uncertain`, and one under 2 percent is nothing. Parts that would change what the scene is, such as the
water or the Sun, are not left out.

### The sky kit starts from the standard look

`SkyGame::new(controls, camera, update)` begins with `Look::standard()`, and `with_look` replaces it. The kit prints what each
request became once at the start, with the reason for each fallback. Read that line first when a picture is missing something.
Directions: +Y is up, north is −Z, east is +X, and distances are in metres.

Choose a device for a headless picture with `SkyGame::headless_device`. It states the same preferences as the window, so both
get the same recipe.

### Controls have one model

One declaration gives a slider, toggle, text field, readout or table on both platforms. A person's edit is clamped and
counted, because a slider dragged too far should stop at its end. A value from code or a parameter file is refused by name when
it is wrong, and the file's other values still apply (`Controls::apply_file`).

A reloaded game may declare different controls, so **the whole set is replaced at once** (`replace_declarations`). Old
handles then name nothing, and an edit not yet taken is dropped, never given to the control that took its place. Merging by
key lost, because it needs a rule for every kind of change. The Mac panel rebuilds its rows inside the same window. A page
reloads.

### The profiler measures nothing itself

It shows the timings the frame host already collects. A second timer would disagree with the first.

- **Timestamps are read back in a later submission,** after the frame has finished (`resolve_if_ready` in
  `crates/thrum-render/src/timing.rs`). Reading them in the frame's own submission would save one, but Metal then returned
  stale or zero times (M3 Max, November 2026).
- **Off costs nothing.** `FrameHost::set_timing_requested(false)` stops the GPU timestamps. Hiding the rows alone would go on
  paying for them. A run that writes a report keeps timing on.
- **A missing number shows its reason, never zero.** The causes are no timestamp support, timing off, a faulted batch, or no
  recent frame. Chrome rounds to 0.1 ms, so a cheaper pass reads "< 0.1 ms".
- **Rows are medians of the last 120 frames,** refreshed four times a second, and go stale after 2 s (`profile/window.rs`).
  The window empties when the profiler is switched or the device replaced.
- **"Callback interval" is when the shell was asked for a frame.** It is not the display's rate.
- **Shared work is shown as shared** (`profile/system_costs.rs`). A pass names its owners. Overlapping time of two systems
  goes to the pair, and time with an unknown owner stays unassigned. Splitting it between them would invent a number.

## Known limits

- **`with_apple_quality_governor` can do nothing.** It and `with_recipe_temporal_sampling` choose MetalFX only where the Apple
  tile recipe is already running. Only a look with rays, or one that is governed, asks for that recipe
  (`Look::prefer_apple_tile_with` in `crates/thrum-render/src/look.rs`), and only on a Mac that has them. The standard look
  has rays, for its light probes, and so does a governed one. Any other Mac scene gets the portable recipe. The line printed at
  the start names the recipe and not the lost request. The preference is applied in two places, `app/device.rs` for the
  window and `sky/capture.rs` for headless pictures, so change both or a capture stops matching the window.
- `Game` holds several methods that only the Mac window calls, such as `window_device_fault`.
- A still scene is drawn at the display's full rate. Nothing idles the host.
- The shells print faults and keep nothing for the next start, so a crash leaves no report.
- `MobileGame` is separate from `Game`, and nothing adapts one to the other, so a `SkyGame` does not open on a phone.
