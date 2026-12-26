# The Apple tile recipe: one frame graph, two ways to run it

An Apple GPU draws a frame in small tiles that live on the chip. A target that nobody reads later never has to reach main
memory, and Apple's own GPU features work straight on Metal. This module lets a frame use both without a second renderer.
A game sees the same picture from the same scene. It gets a smaller memory footprint, MetalFX, and the ray and mesh features
that need the Apple recipe.

General terms are in [the glossary](../GLOSSARY.md). [Presentation](../APPLE-PRESENTATION/DESIGN.md) owns reconstruction, the
governor, extended range and pacing. [The hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md) says
when the whole renderer would be written in Metal. Paths below are inside `crates/thrum-render/src/`.

## The shape

- **`Recipe`** (`capabilities/recipe.rs`) is `Portable` or `AppleTile`, chosen once for each device. Passes read it from
  `DeviceCapabilities` and never probe the device themselves.
- **The frame graph** (`graph.rs`) is the same for both recipes. Passes declare what they read and write. The graph orders
  them, drops unused ones, shares memory between targets and decides which targets are memoryless.
- **The native segment** (`apple_tile/segment.rs`, `graph/native.rs`) is the one place where raw Metal commands join a frame.
- **The display pass** (`synthetic/display.rs`) turns the finished linear picture into the image that is shown.

### How a recipe is chosen

`AppleTile` needs the Metal backend, unified memory, and a device that says transient targets save memory. `Portable` is the
default. `THRUM_RECIPE=portable` or `apple-tile` names one. Naming a recipe the device cannot run is an error, never a quiet
change to the other, so a test always measures what it says. A Mac window prefers `AppleTile` when the device has a feature
the host lists in `prefer_apple_tile_with`, such as ray queries (`thrum-app/src/app/device.rs`). That preference never
overrides a named recipe and never stops a launch. A look lists ray queries when it asks for rays
(`Look::prefer_apple_tile_with` in `look.rs`), as the light that bounces in the standard look does. So on a Mac that traces
rays a 3D game made with the SDK runs `AppleTile` with MetalFX, and `status` in `thrum mcp` says so. Without
`Look::bounce`, and in 2D, it runs `Portable`.

### A frame

1. The scene passes draw colour, motion, reactive coverage and depth, with whatever the contributions add.
2. Reconstruction runs: a compute pass, or a native segment.
3. The result, with the glow that bloom gathered from it, is the `PreToneInput`: linear colour, motion, exposure and
   extent.
4. The display pass adds the glow and tones it, and the interface draws over that. Then it reaches the drawable.

### Who owns each kind of state

| State | Owner |
|---|---|
| Recipe and device facts | `DeviceCapabilities`, captured once for each device generation |
| Pass order, target lifetimes, storage modes | the compiled graph |
| Queue, submission order, completion, retirement | `FrameHost`, the only submitter |
| Native objects and their history | the provider, inside its generation |
| Whether that history may be reused | `NativeState` |

## Decisions that bind

### The graph works out memoryless storage

No pass asks for a memoryless target. The graph grants it when a target is only an attachment, is cleared or discarded on
load, and has no later reader, and it records the reason when it refuses. Targets that share one allocation must all
qualify. A hand-written flag would go stale the first time somebody added a reader, and the read would return garbage.

The answer depends on the compiled variant. The stars read depth, so the night graph stores it. The day graph does not, so
`synthetic/target_storage.rs` prepares a separate memoryless day depth beside the stored night one. `storage_report` prints
the storage mode Metal really used. Do not call the saving a bandwidth saving: it is the size of the targets not
allocated, and compression and caches decide the traffic.

### The drawable comes last

`compile_late_surface` splits the passes in two: what runs before the drawable is acquired, and what needs it. The second part
must be one unbroken run at the end holding exactly the passes that depend on the surface. Otherwise compiling fails with
`GraphError::SurfacePhase`. So a new pass cannot quietly make the frame hold a drawable during scene work.

### The native segment

wgpu refuses to mix its own commands and raw ones in one encoder, in either order, even when the raw part does nothing.
`thrum-render/tests/native_segment/` pins this. So the frame is split. The current wgpu encoder is finished, a separate
wgpu-owned encoder is used only for raw commands, and a fresh one carries on. `FrameHost` submits all of them, once and in
order. There is no second queue.

A provider implements `NativeProvider` and `PreparedProvider`. A view has one at most, chosen in `synthetic/preparation.rs`.
The rules it lives by:

- It ends every encoder it opens on the command buffer. It never commits, enqueues or waits.
- It declares every read and write. What it writes must already be initialised and never transient. It uses nothing as
  an attachment and never touches the drawable (`graph/native.rs`).
- **It initialises its outputs through wgpu first.** wgpu cannot see a raw write. It would clear the texture before the
  next read.
- **It always has a prepared portable twin** with the same inputs and outputs. The twin runs when the recipe is portable,
  when preparation is refused or the provider is rejected between frames, on request, or where pictures are always drawn
  whole ([why](../APPLE-PRESENTATION/DESIGN.md#a-picture-drawn-whole-is-rebuilt-by-taau)), and the report gives the
  `TwinReason`.
- A refused or rejected provider stays on its twin until its targets are rebuilt, not frame by frame, because switching back
  and forth would flash. A Metal error on its command buffer does not select the twin. It is handled as a lost device.
- Its history becomes invalid when a frame is encoded and then dropped. Metal may already have advanced it. The exception is
  a TAAU twin whose drawable was refused, because its history is only accepted on submission.

When recording a raw command buffer fails, the device has usually gone. Encoding returns normally with the segment marked as
failed, and the host's device check right afterwards chooses recovery. Panicking there would lose the recovery path.

MetalFX is the provider that ships. `apple_tile/witness.rs` is a small copy-and-select provider for tests, and it exercises
ordering, refusal, reset and replacement without MetalFX.

### Everything before tone is one replaceable input

`PreToneInput` is the only way into the display pass. TAAU, MetalFX and 2D sprites each hand over the same few
fields, so a new reconstructor needs no change to toning, capture or the interface.

An 8-bit picture is made in two passes. The first writes encoded sRGB into `Rgba8Unorm` with a small dither that leaves pure
black and white exact. The second copies it to the surface unchanged (`present.wgsl`). Doing both in one pass would save
a target. It was not done, because Metal's fast maths gives no promise that the merged shader produces the same bytes, and the
reference pictures and captures read that 8-bit image. On an extended-range surface one float pass writes straight to the
drawable, and [the first pass is left out](../APPLE-PRESENTATION/DESIGN.md#extended-range).

### Encoding stays on one thread

On the Mac's Apple tile recipe, fixed full-screen draws are prepared as bundles (`command_recording.rs`). A helper thread
that finishes the encoder before the native segment also exists, but only as a diagnostic. It took work off the render
thread, and waiting for it made the frame longer. `THRUM_COMMAND_RECORDING=direct`, `serial` or `parallel` compares the
paths in a v1-game built with `creation-counters`.

### Winning depth and identity

A tool or a capture can ask which surface won each pixel (`synthetic/forward_observation.rs`), for depth alone or depth with
identity. The target must be prepared for it. An ordinary one prepares and pays nothing.

- Depth is copied after the last opaque draw and before later effects, so it is the raster depth, not a reconstructed one.
- Identity is a fourth `R32Uint` target written by a continuation pass, after the sky and built-in shapes have drawn. A
  device needs four colour targets and 20 bytes a sample. Fewer is a refusal with a reason.
- Each producer is granted its own range of codes. Code 0 on clear depth means sky. Code 0 on occupied depth means a surface
  that does not say what it is. A reader must keep these two apart.
- If one opaque producer in the view cannot write identity, identity is refused and depth stays available. A partly filled
  answer would name the surface behind the one that is visible.

[COOKED-DRAW](../COOKED-DRAW/DESIGN.md) supplies codes for cooked meshes. Only the renderer's tests
read them so far: no [capture](../../CAPTURE.md) does.

## Rules that must hold

| Rule | Where it is held |
|---|---|
| A named recipe runs or fails; it is never replaced | `capabilities/recipe.rs` and its tests |
| Memoryless only without a later reader | `graph.rs`, `graph/storage_tests.rs` |
| Surface passes are the last, unbroken part | `compile_late_surface` in `graph.rs` |
| Raw and wgpu commands never share an encoder | `tests/native_segment/` |
| Raw and WGSL work in one submit give the same bytes | `tests/native_segment/`, on a fixture of its own |
| Both forms of the display pass are prepared before play | `synthetic/display.rs` |

`tests/` is `crates/thrum-render/tests/`.

## What was tried and failed

- **Writing the frame's commands straight in Metal.** It would remove some small allocations inside wgpu but needs its own
  hazards, lifetimes, surface and recovery. No measured frame needed it.
- **Finishing an encoder on a helper thread.** The join cost more time than the split saved.
- **Raw writes to the drawable.** wgpu does not learn that the surface was written.
- **Reading saved target bytes as saved traffic or resident memory.** They are different numbers.

## Known limits

- Tile shaders and Metal's newer command queue are not used. The recipe's own gains are memoryless targets and the native
  segment.
- A MetalFX generation holds its TAAU twin's histories too, unless pictures are always drawn whole and the twin rebuilds
  them all. That is the price of falling back without a stall.
- The recipe is fixed for a device's life. Changing it means a new device.
