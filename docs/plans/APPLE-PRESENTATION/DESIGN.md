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
  pick MetalFX on the Apple tile recipe and TAAU elsewhere. `Governed` also starts the governor, with either.
- `Reconstruction` is the prepared result: `Off`, `Taau`, `MetalFx`, or `Reference`, a 32-sample average used by tests.
- `RenderScale` is one of five steps: 100, 85, 75, 67 or 50 % (`render/synthetic/scale.rs`). The governor stops at 67 %.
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
counts the created objects. TAAU has a faster pipeline for full scale, prepared beside the general one, so crossing 100 % compiles nothing either. The cost is memory: at 50 % the targets are still full size.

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
- **A lamp that comes on is seen at an edge too.** What an edge held in the dark is a possible mixture of the lit wall and
  the dark pane before it, so nothing refused it, and a dark line stood round the pane for half a second. Now the pass
  holds the middle one of the new samples round an edge against the brightest and the darkest of the history there, and
  lets go of what is much too dark or too bright (`silhouette_change`). Something thinner than the jitter finds in each
  picture is never in the middle, and keeps its history. In the picture in which a lamp jumps (`jumped` in `cluster.rs`)
  the outermost samples are asked wherever that lamp may reach, and the slightest crease counts as an edge: pixels that
  did neither stood as dark dots along the foot of a wall.
- **The shadow of a lamp that is carried keeps four fifths of its history.** Held to the new picture's neighbourhood, that
  history is at most a pixel behind. Without it the shadow had a ragged rim. A lamp that jumps still drops all of it.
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

### A picture drawn whole is rebuilt by TAAU

A full screen that the governor has brought down to two thirds draws every pixel that it shows, and the layer stretches
the picture. There is nothing to enlarge then, and MetalFX does no more than smooth edges. It needs a command buffer of its
own for that, and the passes on either side wait for it. TAAU's full-scale pipeline takes 1.4 to 1.8 ms less of each
picture (M3 Max, 2304 × 1490, 26 December 2026), and its edges lie nearer to a supersampled picture and move less
(`still_edges_are_smooth_and_stay_still` in `tests/metalfx_reset.rs`). So such targets are built with the TAAU twin alone
(`always_whole` in `governor.rs`, `TwinReason::AlwaysWhole`), and hold no history of MetalFX's.

### Pictures made up between those that are drawn

A player can have every second picture made up by MetalFX's frame interpolator, which gives a scene that takes 10 ms a
picture on a 120 Hz panel every refresh. It is `makes_up` of a player's window settings, off to begin with, because a
picture that lies between two others can only be shown once the second is drawn. So everything is seen a refresh later.

- **It works on the finished picture without its interface,** so no word on the screen is bent. The drawn picture goes into
  a texture, `MTLFXFrameInterpolator` makes the one before it from that and the last, and the interface is drawn over both
  (`render/runtime/between.rs`, `apple_tile/metalfx/between.rs`).
- **The two go to the screen as two presents.** The made-up one waits for the drawable of its refresh and the drawn one
  for the next (`present_drawn` in `app/app/render_actor.rs`). The display link keeps the panel's rate while the game
  draws at half of it.
- **The governor plans with what is left.** The interpolator's time comes off the two refreshes that a drawn picture has.
- **It runs where a Mac offers it:** macOS 26, a chip that MetalFX supports, a screen in extended range and a 3D game.
  Anywhere else the setting does nothing.

### History is accepted when the frame is submitted

There is one queue, so a history written by a submitted frame is ready before the next one reads it, and waiting for
completion would lose a frame. A dropped frame must not advance it. A camera cut, a new generation or a new output extent
resets it. A render scale change does not: the passes rescale the lookup. An execution error is only seen on completion,
after up to two later frames may have read bad history. It takes the device-loss path, which resets everything.

### The governor

`render/governor.rs` is a pure policy with no clock and no GPU types. `render/runtime/governor.rs` feeds it and applies what
it decides at a frame boundary.

- **Where it runs.** `govern` in `app/device_picture.rs` starts it for a `Governed` look, whichever way the picture is
  rebuilt. Every 3D game of the SDK has such a look unless it says otherwise, on the Mac, on an iPhone and in Chrome. Its
  offscreen pictures are not governed: nobody plays them, and other work on the machine would change them. v1-game starts
  the governor itself.
- **What limits a frame comes first.** A frame's cost is told in three parts: the graphics chip's time, the longest any one
  thread worked, and how much of that was the world's rules. The wait between encoding a scene and submitting it is the
  display holding back a drawable, so it counts as nobody's work (`FrameSample::surface_wait`). `Limit` names the answer:
  the graphics chip, making pictures, the rules, or something outside the game when pictures are late and both had time.
  Only the first makes the picture plainer. A lower size did nothing for a slow thread but lose sharpness.
- **Budget.** 85 % of the display interval, so that quality gives way while a picture still has a margin. The graphics chip
  is over it only for what it takes beyond the budget and beyond the slowest thread, since the two overlap.
- **Down.** Three frames in a row too long for the graphics chip take one step. Where nothing timed the chip, three missed
  display ticks do, if the processor had time to spare.
- **The order.** Parts give way one after another, each as far as it goes: size, water, air, lamp shadows, bounced light,
  contact shading, an effect's own settings, reflections (`governor::Order`). A game sets its own with `Look::gives_way`.
  The size goes first because it is one uniform and keeps every effect, and it stops at two thirds of the display in each
  direction, counted with the output scale. That is the owner's floor. Under it the picture looks soft whatever else is on.
- **When all is given and pictures still come late,** a display faster than 90 Hz shows every second refresh. An even 60
  looks better than an uneven 80, and the time saved gives quality back. The display link is asked for half its rate, and a
  page leaves out every second callback. A frame limited by a thread goes there without losing quality on the way. A picture
  is late when it took longer than a whole refresh, or when a display tick went without one while the game had no margin; 30
  of the last 128 decide. Using the margin up is not enough: a game that takes 7.2 of 8.3 ms shows every picture in time.
- **The fast rate comes back** a second later, when 12 of the last 16 frames would have fitted one refresh at the smallest
  size. A rate that is lost again within 64 s waits twice as long, up to 64 s. Two refreshes can hold more updates of the
  world than one does, and a page makes some of them in the callback that draws nothing, so each cost says how many updates
  it holds (`FrameCost::updates`).
- **Up.** One step at most each second, and only when 12 of the last 16 frames would still fit in 93 % of the budget. The
  estimate enlarges only passes that grow with pixels. The native scaler's time is treated as fixed. A step that did not
  hold is tried again after twice as long, up to 64 s, or quality would pump at the edge of the budget.
- **Heat.** A thermal state of fair holds every part but the size one step down, and serious two.
- **Stale samples.** Each change starts a revision. A sample from an older revision, from a frame during a target build, or
  from the first frame after one is ignored. Without this each resize lowered the quality.
- **A page learns the display's rate from its callbacks,** and a scene that is too heavy also comes on every second one. So a
  slower rhythm is believed only after 40 callbacks in which nothing was late (`app/web_cadence.rs`). Without GPU timestamps
  the interval between pictures stands for the chip, over at 1.25× and fine at 1.10×. It cannot see spare time. So how soon
  the browser says that a picture was finished tells whether one refresh would do.
- **What an agent reads.** `status` of `thrum mcp` answers with `look.rate`: the order, what gave way, what limits the
  pictures and why (`crates/thrum/src/game/play/hosted/picture.rs`).

An effect joins by declaring a `QualityKnob` with `governor_steps`, a value for each of its three levels
(`render/contribution/quality.rs`). Which part of the order a control belongs to follows from what declares it
(`knobs_by_part` in `render/runtime/governor.rs`).
A stepped knob may reset its own history, never the view's, or every step would flash. The first value applies as soon as the
view is governed, so it can differ from the ungoverned default. The governor changes only the picture: no simulation
value, collision or rule may read it.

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

### Full screen runs at the panel's own rate

A window and a full screen both ask the display link for the panel's rate and never for more (`app/app/display_link.rs`). A
panel that does not say its rate is asked for 60. Full screen holds the rate fixed. When the governor finds that a fast
panel cannot be kept up with, it asks for half, because an uneven 80 frames a second looks worse than an even 60. A
fixed-rate view also refuses a target that has passed or an interval already served, so it never shows two frames in one
interval and none in the next.

The output scale is the size the picture is rebuilt for before the layer stretches it over the panel. The rebuilder, bloom
and the display pass all work at that size, whatever the picture is drawn at, so no render scale lowers what they cost. A full
screen on a panel faster than 60 Hz starts with the whole panel. When the governor has drawn the picture at two thirds and
the graphics chip is still too slow for half a second, the output comes down to two thirds as well
(`FittedOutput` in `app/app/output_scale.rs`). The picture keeps every drawn pixel and loses only the scaler's sharpening.
There an M3 Max takes these milliseconds for a picture with the standard look, at 2304×1490 (26 December 2026, in turns,
nothing else drawing). A 120 Hz panel leaves 8.33, and the governor aims at 7.08.

| Scene | Before quads shared their work | Now | Everything given up |
|---|---|---|---|
| Yard | 12.6 | 7.7 | 7.0 |
| Town of 5,000 solids | 14.1 | 8.9 | 8.0 |
| Street of 12 lamps | 18.2 | 12.0 | 9.1 |
| Room of four lamps | 21.4 | 13.5 | 11.0 |

Played at 120 a second for 20 s with everything given up and nothing else running, the yard got a picture for all
but 4 of 2,400 refreshes. The town missed 297, the street 287 and the room 625, so those three settle at 60. The yard has a
millisecond to spare: beside a Mac's other builds it missed 87 to 285. The output stays down until the
full screen or the display is left, because new targets take a moment to build and going back would bring the load back. The
owner's floor for the output scale is 67 %. v1-game's `THRUM_MAC_OUTPUT_SCALE` and `THRUM_MAC_FRAME_RATE` force either. A 2D
view always uses 100 %. Below 100 % the interface is drawn at the output size too, and pointer positions, which are in
backing pixels, must go through `map_picture_point` (`app/app/interface.rs`).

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
| What each limit costs, on recorded frame times: nothing for a thread, and no size under two thirds | `tests/governor_load.rs` |
| The rate is halved only for missed refreshes, and comes back however the chip is timed | `tests/governor_load.rs` |
| A drawable's wait is not the processor's work | `tests/prepared_paths.rs` |
| No display is asked for more than its own rate | `app/app/display_link.rs` |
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

- `SdrToneMap::Reinhard` has no extended-range form. On such a surface it is drawn with the `NeutralHighlights` curve.
- The governor cannot shorten the processor's work. A game that misses refreshes for its rules or for making pictures ready
  keeps its quality and shows every second refresh of a fast panel.
- The refresh account records when present was called, not when the pixels reached the panel. A capture cannot prove smooth
  motion.
- A 2D scene takes no reconstruction. The host refuses one (`FrameError::SpriteReconstruction`).
- TAAU rebuilds edges and texture. It cannot make detail that no jitter sampled, so grids finer than a drawn pixel still
  shimmer at 50 %.
- Nothing here has run on a real iPhone. Its shell now sends the governor the screen's refresh and the phone's heat.
- Only v1-game passes a store of cooked pipelines (`Config::metal_preparation`). Games made with the SDK compile from WGSL.
- Full screen at 120 Hz is reached by the yard alone, and only timed off-screen. Nobody has yet watched a panel for a
  minute with `--thrum-full-screen 60`. [The roadmap](../ROADMAP.md) says when it matters.
