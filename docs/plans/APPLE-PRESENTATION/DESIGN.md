# Presentation: rebuilding, pacing and showing the picture

This module turns a jittered, often reduced-size 3D frame into a sharp picture at the size of the window, on the screen's
beat, in the brightness range the screen has. The scene's `Sampling` gives it antialiasing and, where the governor runs, a
resolution that follows the load. A Mac that can show them gets highlights brighter than white. It covers every platform.
Only MetalFX, extended range and pipeline archives are Apple's.

General terms are in [the glossary](../GLOSSARY.md). [The Apple tile page](../APPLE-TILE/DESIGN.md) owns the frame graph's
storage, the native segment and the display pass. [POST-PROCESS](../POST-PROCESS/DESIGN.md) owns the tone curve. Code paths
below are inside `crates/`. `render/` stands for `thrum-render/src/` and `app/` for `thrum-app/src/`.

## The shape

Three sizes matter, and most mistakes here confuse two of them.

- The **backing extent** is the window in physical pixels.
- The **output extent** is backing × output scale. Every target, history, scaler and the drawable has this size. Changing
  it builds a new generation of targets.
- The **drawn extent** is output × render scale. It is the top-left rectangle of those same targets that the 3D passes
  fill. Changing it costs nothing.

The main types:

- `Look` and `Sampling` (`render/look.rs`) are what a game asks for: `Spatial`, `Taau`, `Recipe` or `Governed`. The last two
  pick MetalFX on the Apple tile recipe and TAAU elsewhere. `Governed` also starts the governor, but only with MetalFX.
- `Reconstruction` is the prepared result: `Off`, `Taau`, `MetalFx`, or `Reference`, a 32-sample average used by tests.
- `RenderScale` is one of five steps: 100, 85, 75, 67 or 50 % (`render/synthetic/scale.rs`).
- `FrameHost` (`render/runtime.rs`) owns the frame slots, histories and governor.
- `ExtentTransition` (`render/runtime/extent_transition.rs`) builds the next generation of targets away from the frame loop.
- The render actor (`app/app/render_actor.rs`) is the Mac thread that runs the world, encodes, acquires and presents.

### A Mac frame

1. The display link wakes the main thread, which hands the worker one request. There is one request slot and one reply slot,
   and no queue. The worker (`render/frame.rs`) runs each request in its own autorelease pool, or Apple's objects pile up.
2. The worker applies edits, looks at the wanted extent, and tells the governor about the display and any missed ticks.
3. It waits for a free frame slot, until 3 ms before the target time at the latest.
4. The world advances. This happens even when the picture is then refused, so a slow GPU never slows the game's clock.
5. The scene is encoded, reconstruction included.
6. Only now is the drawable acquired. The display pass is encoded into it, and the frame is submitted once and presented.

Acquiring last keeps a drawable for the shortest time and lets a refused frame cost no drawable. The graph enforces it (see
[the Apple tile page](../APPLE-TILE/DESIGN.md#the-drawable-comes-last)). Chrome runs the same order inline in its animation
callback (`app/web.rs`). The iPhone runs it on its render owner under a surface lease (`app/ios_lease.rs`).

### Who owns each kind of state

| State | Owner |
|---|---|
| Display headroom, refresh, thermal state, full-screen mode | the main thread, read there and sent with each request |
| World, slots, drawable, surface configuration | the render worker |
| Render scale and quality tier | the governor when it runs, otherwise the host's caller |
| Colour, depth and coverage history | TAAU, one pair shared by the frame slots |
| MetalFX's own history | the native scaler, one for each output extent |
| Which history may be read | `render/synthetic/history_gpu.rs`, by `HistoryKey` (`ViewHistory` beside it is test-only) |

## What a contribution writes

Every pass that draws into the scene, the engine's or a game's, keeps one contract with reconstruction. Break it and the
picture ghosts, shimmers or smears.

- Colour is scene-linear `Rgba16Float`, multiplied by the pre-exposure.
- Depth is reversed-Z: 1 at the near plane, 0 at infinity.
- Motion is `Rg16Float`: the previous pixel position minus the current one, in drawn pixels, computed from **unjittered**
  positions. A surface with no past, such as one just spawned, writes `(65504, 65504)`. The rule is stated in
  `render/contribution.rs`.
- The sky writes motion too, from the camera, and from the Sun's own path on the disc (`render/atmosphere/sky.wgsl`).
- Reactive coverage is `R8Unorm`: how far to distrust history here. Transparent and changing things need it.
- Textures are read through `textureSampleBias` with the view's bias, `log2(drawn / output) − 1`. Without it a reduced
  scale looks blurred, because mips are chosen for the smaller picture.
- An encoded frame can still be dropped. Commit histories and uploads only in `SceneContribution::submitted`.

The raster position is jittered over 32 Halton (2, 3) samples (`render/synthetic/view.rs`). Anything that rasterises must
use the jittered matrix, and anything that computes motion the other one.

## Decisions that bind

### Render scale changes a rectangle, not a texture

Targets are allocated at the output extent, and a scale step moves the viewport, the scissor and some uniforms. So the
governor can step on any frame without a new texture, bind group or pipeline. `dynamic_scale.rs` in `thrum-render/tests/`
counts the created objects. In views with volumetric air TAAU has a faster pipeline for full scale, prepared beside the
general one, so crossing 100 % compiles nothing either. The cost is memory: at 50 % the targets are still full size.

### TAAU is the portable reconstructor, and it keeps coverage

`render/synthetic/taau.wgsl` is one compute pass. It takes motion from the nearest depth in a 3×3 neighbourhood, filters the
current samples with Mitchell, reads history with Catmull-Rom, clips history to the neighbourhood in YCoCg, and blends at a
nominal history weight of 0.97. These choices exist for reasons that are easy to undo by accident:

- **Catmull-Rom history.** Bilinear history blurs a little more on every frame of slow camera motion.
- **Colour is averaged as it will be shown.** Each sample is weighted by `1 / (1 + luminance / white)`. Averaged as light, a
  tenth of a pixel of sky or lamp fills the whole pixel, and the edge is drawn in steps.
- **At full scale an edge keeps the whole mixture.** The jitter shows a silhouette one side at a time, so a history texel
  there may hold any share of both surfaces. Only a surface in front of both, which has moved away, is refused. Matching the
  history to this frame's one sample threw it away on every other frame. History weighs 0.88 there once the picture moves,
  because each frame of movement resamples it.
- **Below full scale an edge keeps two layers.** A history texel holds either colour and a depth, or two depths and how much
  the nearer covers. The sign of its alpha says which, so never filter it as plain colour. A thin post at half scale is
  missed by most jitters, and the pair lets it survive those frames.
- **Old depth only suggests where to look.** A layer is kept only when the current frame has samples of it. From one frame,
  a foreground that was not sampled looks the same as one that has left, and keeping it left ghosts.
- **The nearer face wins.** When a closer surface covers the pixel's centre, stored coverage is refused. A looser test let a
  post show through the beam that crossed it.
- **Random rounding into half floats.** Plain rounding stops an average short of its true value and leaves bands.
- **History stores pre-exposed colour** and is rescaled by the ratio of the two exposures when it is read.

### MetalFX is a prepared option with TAAU behind it

On the Apple tile recipe the same inputs go to Apple's temporal scaler through a
[native segment](../APPLE-TILE/DESIGN.md#the-native-segment) (`render/apple_tile/metalfx.rs`). The TAAU twin is always
prepared at the same extent. If the device refuses the scaler, or the simulator has no MetalFX, the twin runs without a
stall and the frame report says why. It costs the twin's histories in memory.

The scaler takes one input range for its life, 1× to 2×, which covers every render scale. It is created with
`requiresSynchronousInitialization`, so its first frame is already the final quality.

Exposure goes in a one-texel texture holding a quarter of the gain, with a pre-exposure of 1. The quarter is constant, so
MetalFX still sees the true exposure ratio between frames. It averages and clips after a curve of its own that bends at
white. The quarter keeps highlights apart up to about a thousand times white, and the glow takes little more than that from
any texel. Do not raise the pre-exposure to reach brighter ones: at 428 the picture sat in the straight part of the curve,
edges were twice as far from a supersampled picture, and a still one shimmered.

### History is accepted when the frame is submitted

There is one queue, so a history written by a submitted frame is ready before the next one reads it, and waiting for
completion would lose a frame. A dropped frame must not advance it. A camera cut, a new generation or a new output extent
resets it. A render scale change does not: the passes rescale the lookup. An execution error is only seen on completion,
after up to two later frames may have read bad history. It takes the device-loss path, which resets everything.

### The governor

`render/governor.rs` is a pure policy with no clock and no GPU types. `render/runtime/governor.rs` feeds it and applies what
it decides at a frame boundary.

- **Where it runs.** `govern` in `app/device_picture.rs` starts it only when the look is `Governed` and reconstruction is
  MetalFX. v1-game starts it itself, on the Mac and in Chrome.
- **Budget.** 85 % of the display interval. On the Mac a frame costs the slower of GPU time and render-thread time, because
  the two overlap. In Chrome it costs GPU time.
- **Down.** Three frames in a row over budget, or three missed display ticks, take one step: render scale first, down to
  50 %, then the quality tier, 0 to 2. Scale goes first because it is one uniform and keeps every effect.
- **Up.** One step at most each second, and only when 12 of the last 16 frames would still fit in 93 % of the budget. The
  estimate enlarges only passes that grow with pixels. The native scaler's time is treated as fixed. Tiers return first.
- **Heat.** A thermal state of fair holds tier 1 or lower quality, and serious holds tier 2. It does not touch the scale.
- **Stale samples.** Each change starts a revision. A sample from an older revision, from a frame during a target build, or
  from the first frame after one is ignored. Without this each resize lowered the quality.
- **Chrome without GPU timestamps** uses the animation interval, over at 1.25× and fine at 1.10×. It cannot see spare time.

An effect joins by declaring a `QualityKnob` with `governor_steps`, one value for each tier (`render/contribution/quality.rs`).
A stepped knob may reset its own history, never the view's, or every step would flash. The first value applies as soon as the
view is governed, so it can differ from the ungoverned default. The governor changes only the picture: no simulation
value, collision or rule may read a tier.

### A new size is built beside the running one

Resizing makes a whole generation of targets, and doing that in the frame loop stops the picture. So `ExtentTransition`
builds it on its own thread while the old one keeps drawing and the layer stretches it. Requests for size alone wait until
100 ms have passed without a change. A change of backing scale, pixel format or device starts at once. A stale result is
dropped on that thread.

The switch happens between frames, and waits while the preparation thread has a job. The surface is configured once. If that
fails the old configuration is set again before any drawable is taken, because wgpu already remembers the size that failed.
Configuring makes wgpu wait for all submitted work, so it must happen once for a resize, not once for a drag step.
Chrome and the iPhone rebuild between frames instead, once no frame is pending.

Entering full screen is held as one change. The mode comes from AppKit's will and did notifications, not from winit's flag,
which pairs the new scale with the old size for longer than any debounce (`app/app/window_mode.rs`). After 3 s without a
notification the window's own style is believed.

### Full screen runs at 60 Hz and full resolution by default

On a panel faster than 60 Hz, a full-screen view asks the display link for a steady 60 Hz and a window asks for the panel's
rate (`app/app/display_link.rs`). An uneven 80 frames a second looks worse than an even 60. A fixed-rate view also refuses a
target that has passed or an interval already served, so it never shows two frames in one interval and none in the next.

The output scale exists to reach 120 Hz, since render scale cannot. MetalFX and the display pass work at the output size. On
an M3 Max with its 3456×2234 panel (27 November 2026) a frame took about 4.3 ms, plus 0.39 ms for each million output pixels,
plus 1.0 ms for each million drawn. No render scale brings that under 8.33 ms at panel size. The owner's floor for output scale
is 67 %. The default is 100 % (`mac_fullscreen_output_scale` in `render/capabilities.rs`), so today the machinery runs only
when it is forced. Try both with v1-game's `THRUM_MAC_OUTPUT_SCALE` and `THRUM_MAC_FRAME_RATE`. A 2D view always uses 100 %.
Below 100 % the interface is drawn at the output size too, and pointer positions, which are in backing pixels, must go
through `map_picture_point` (`app/app/interface.rs`).

### Extended range

The Mac window reads the screen's current and potential headroom on the main thread at each tick (`app/app/display.rs`). If the
screen can go above white, the surface becomes `Rgba16Float` in extended linear sRGB, where 1.0 is paper white. Chrome and
the iPhone draw 8-bit.

- **The surface upgrades and never goes back.** Moving to a plain screen sets headroom to 1. A format change means a new
  generation, and people drag windows between screens often.
- **Headroom is a uniform.** It changes with brightness and battery, many times in a session.
- **The curve lifts highlights only.** `SdrToneMap::Standard` gives the same picture on both kinds of screen up to 1.5 stops
  above middle grey. At headroom 1 the `Standard`, `NeutralHighlights` and `Filmic` curves match their 8-bit pictures.
- **Both forms are prepared together,** so the switch compiles nothing. The float form has no dither and needs no 8-bit
  image. The graph leaves that pass out unless a capture reads it.
- **Clamp to the largest half float not above the headroom.** Rounding up would ask for more than the screen has.

### Pipelines are cooked, and an archive only saves time

Compiling Metal shaders at launch is slow, so stages can be cooked ahead (`render/capabilities/metallib.rs`). A cooked stage is
keyed by its shader source, layout, constants, vertex layout, translator and Metal language version. A mismatch
falls back to WGSL and is counted. A local archive (`metallib/archive.rs`) then keeps the machine code for one GPU and one
version of macOS. Its header and digest are checked before Metal sees it. A missing or damaged file is rebuilt during
startup and replaced by a rename. Metal has no error code for a miss, so any failure with the archive is tried again without
it. Only strict mode, used by tests, turns a miss into an error.

This needs patches to wgpu-hal and wgpu-core, kept as copies in `vendor/` with the patches beside them.
`python3 scripts/apple_presentation.py wgpu-pin` compares the copies with the published crates.
[The provenance record](../../provenance/APPLE-PRESENTATION.md) covers wgpu-hal. A wgpu upgrade must also change the
`TRANSLATOR` string in `metallib.rs`, or old cooked stages keep matching.

### Timestamp query sets and Metal's limit

Metal allows one process 32 live timestamp query sets, whichever device asks (measured on an M3 Max, 25 November 2026). Asking
wgpu for one more loses the device. So whatever shares a process with a timed host makes its sets through
`create_timestamp_query_set` (`render/timing/query_sets.rs`). It holds a process lock, tries the allocation on Metal, frees
it, then asks wgpu. A refusal is an ordinary error.
Counting our own sets failed, because wgpu keeps a set alive inside encoders and submissions after we drop it.

A timed host has one set for each frame slot. The readback is separate, so a slow one does not hold the slot. A governed Mac
window allows three reports outstanding and refuses a fourth frame (`render/runtime/frame_timing.rs`).

## Numbers that must hold

| Rule | Where it is held |
|---|---|
| A render scale change creates no GPU object | `thrum-render/tests/dynamic_scale.rs` |
| Governor: 85 % budget, 3 frames down, 12 of 16 up, 1 s apart | `render/governor.rs`, `tests/governor_policy.rs` |
| No stepped knob resets the view's history | `QualitySettings::new` |
| Two frames in flight | `IN_FLIGHT` in `render/runtime.rs` |
| Single-layer history is reused only when depths agree within 1 % or 0.01 m, whichever is more | `taau.wgsl`, `render/synthetic/taau/tests.rs` |
| MetalFX's motion and jitter signs; its resets on refusal and device loss | `tests/metalfx_reset.rs` |
| A refused scaler uses the prepared twin and says why | `tests/metalfx_fallback.rs` |
| The output scale's rounding and the full-screen hold | `app/app/output_scale/tests.rs` |
| The 33rd query set is refused and both devices survive | `tests/timestamp_budget.rs` |
| Extended range keeps the 8-bit picture at headroom 1 | `tests/edr_transform/`, `render/synthetic/display/tests/gpu.rs` |

`tests/` is `thrum-render/tests/`. When you judge a change to reconstruction, watch it move: a reveal behind a post, a thin
rail at half scale and a slow pan over foliage. `node scripts/check_v1_browser.mjs --case taau-crossing` and its siblings
`taau-reveal` and `taau-light` run fixed scenes in Chrome.

## What was tried and failed

- **Resizing the surface with the window's edge.** Each configure waits for the whole device. Setting the layer's drawable
  size directly gives the size two owners, and frequent changes stalled the next drawable for about a second.
- **Scaling up to the panel's size in our own pass, or sharpening there.** It puts back the per-pixel cost that the output
  scale removed. The layer does the stretch.
- **Accepting any history depth between the two layers of an edge.** It let the occluder's old colour through.
- **Darkening the foreground or widening the search to stop ghosts.** It erased distant thin things.
- **A second query set for each slot.** It doubled the count and reached the limit of 32.

## Known limits

- A 3D game made with the SDK asks for `Governed` but states no preference for the Apple tile recipe, so on a Mac it gets
  TAAU and no governor unless `THRUM_RECIPE=apple-tile` is set. In Chrome it has no governor either.
- `SdrToneMap::Reinhard` has no extended-range form. On such a surface it is drawn with the `NeutralHighlights` curve.
- The governor answers slow render-thread time with a lower render scale too. A game limited by that thread loses sharpness
  and gains nothing. The time includes the wait for a drawable, so a slow compositor can look like an expensive frame.
- The refresh account records when present was called, not when the pixels reached the panel. A capture cannot prove smooth
  motion.
- A 2D scene takes no reconstruction. The host refuses one (`FrameError::SpriteReconstruction`).
- TAAU rebuilds edges and texture. It cannot make detail that no jitter sampled, so grids finer than a drawn pixel still
  shimmer at 50 %.
- The iPhone shell sends the governor no refresh or thermal changes.
- Only v1-game passes a store of cooked pipelines (`Config::metal_preparation`). Games made with the SDK compile from WGSL.
- Full screen at 120 Hz has not been reached. [The roadmap](../ROADMAP.md) says when it matters.
