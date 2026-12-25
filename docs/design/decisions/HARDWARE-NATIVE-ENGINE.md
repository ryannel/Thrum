# Use the hardware each device has, and keep one path that runs everywhere

**The choice.** Thrum builds separate paths for hardware that is worth it: Apple's tile memory, MetalFX, ray queries, mesh
stages. One **portable** path runs on every device. It is the fallback, and the reference that the others are compared with.
Designing everything for what all devices share lost, because it leaves most of a Mac unused. Letting Metal and Chrome become
two renderers lost, because a scene would look different in each and every fix would be made twice.

## Frame recipes

A recipe is one way to run the same frame graph on one family of device. There are two, chosen once for each device
(`crates/thrum-render/src/capabilities/recipe.rs`):

- **Portable** is what a device gets unless something asks for more. It uses ordinary stored targets and Thrum's own
  reconstruction. Chrome always runs it, and so do a 2D game and a 3D game whose look asks for no rays.
- **Apple tile** needs Metal, unified memory and transient targets. It adds memoryless targets, MetalFX and ray queries, and
  mesh stages when a launch turns them on. A 3D game made with the SDK gets it on a Mac that traces rays, with nothing set,
  and so does a `SkyGame` scene, because the light that bounces in the standard look asks for rays
  ([how a recipe is chosen](../../plans/APPLE-TILE/DESIGN.md#how-a-recipe-is-chosen)).

Desktop Vulkan would be a third recipe over the same graph. Quality settings scale work inside a recipe and never choose one.

## The rules

- **Ask the device once.** `DeviceCapabilities` is fixed for a device's life, and a pass never probes for itself, or two
  passes could disagree about one device ([C04](../CONTRACTS.md#c04-feature-composition-and-quality--f2)).
- **Every faster path has a fallback that is prepared before play,** and the scene reports which one it got and why. Most
  fallbacks draw the same picture another way, as a shader traces the light probes' rays where the hardware traces none. A
  few look plainer: the Sun's shadows come from maps. What a contact, a query or a digest says never depends on the path.
- **A faster path becomes the default only after it wins a [paired timing](../../PAIRED-TIMING.md)** of a whole frame on that
  device. Until then a scene or a launch asks for it. A gain in one pass can be lost elsewhere in the frame.
  The Apple tile recipe of an SDK game has no such timing on record: it came with the hardware's rays. The book's own table
  has Chrome, on the portable recipe, cheaper than the Mac in the same three scenes
  ([what the look costs](../../sdk/light3d.md#the-look)), so this pairing is owed.
- **Hardware that wgpu calls experimental is opted into at launch** (`HardwareFeature` in `capabilities/hardware.rs`).
- **Every reconstructor reads [the same things](../../plans/APPLE-PRESENTATION/DESIGN.md#what-a-contribution-writes)** and
  hands on a `PreToneInput`. So a new upscaler is a new `Reconstruction` (`synthetic/view.rs`), with TAAU prepared behind it,
  and no pass before or after it changes.
- **Shaders are written once, in WGSL,** and a Mac can load them ready compiled (`capabilities/metallib.rs`). A shader
  written by hand in Metal would be a second copy to keep true.
- **Stay on wgpu.** Raw Metal joins a frame only in [the native segment](../../plans/APPLE-TILE/DESIGN.md#the-native-segment).

**What would change this.** Measured frames where wgpu's own overhead, and not the scene, is what misses the refresh. That
would justify recording a whole frame in Metal, which must then own its hazards, lifetimes, surface and recovery.
