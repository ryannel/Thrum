# The iPhone app

This module runs a Thrum game as an iPhone app: it opens a full-screen window, draws on the display's clock, follows
rotation and the notch, stops cleanly when the player leaves, carries on when they return, and turns touches into the
game's input. It has run only in the simulator, which shows that things work and never how fast they are.

Read this before changing `crates/thrum-app/src/ios.rs`, `crates/thrum-app/src/ios/`, the `ios_*.rs` files beside it, or
`crates/thrum-app/ios/`. Paths below are inside `crates/thrum-app/`. [HOST](../HOST/DESIGN.md) owns how a device is
opened.

## Shape

| Owner | What it holds | Where |
|---|---|---|
| UIKit's main thread | The winit loop, the window, touches, app lifecycle, the display link, the newest display target | `src/ios.rs`, `ios/main.swift` |
| Render owner | The device, renderer and surface configuration; every acquire, submit and present | `src/ios/render.rs` |
| World lane | The world, when the game gives it a thread. An SDK game doesn't: its world steps on the render owner | `thrum_core::sim`, `src/inline_lifecycle.rs` |

A game implements `MobileGame` in `src/ios/game.rs`, a separate trait from the `Game` the Mac and browser share. An SDK
game never sees it: `crates/thrum/src/game/play/ios.rs` implements it for them all.

`ios/main.swift` does what winit 0.30 can't: it joins the window to a UIKit scene, runs the `CADisplayLink`, and removes
old windows. winit doesn't close a window when it is dropped, and the drawing layer outlives it, so the bridge detaches
both.

**A frame.** The display link asks for 120 Hz and accepts 60. Main keeps the newest target and sends one job at a time.
The render owner advances the world, encodes, and then, in one short section, acquires a drawable, submits and presents.
The reply wakes main.

## The surface lease

iOS can take the surface at any moment, for rotation or for the background, while the render owner may be about to use
it. The lease in `src/ios_lease.rs` settles who may touch it: a lock around the surface, and an epoch number.

- **UIKit never waits.** It only tries the lock. If the render owner holds it, main finishes the removal when the next
  reply arrives. Waiting would freeze the app, and iOS kills an app that is slow to enter the background.
- **Revoking raises the epoch first.** The render owner checks the epoch after acquiring and again before presenting,
  and drops a drawable from an older one. A revocation after the last check can let one picture through, onto the old
  layer while it is still attached. That is harmless.
- **The section is short.** Encoding happens before it. Holding the lease for a whole frame would make every removal
  late.
- **Work that a world tick submits asks for the same permission** (`TickPermission`), since it uses the same queue.

## Leaving and returning

iOS stops an app that uses the GPU in the background. On suspend the shell stops the display link, marks the app as in
the background, releases the surface, clears held input and asks a world on its own lane to pause. After that nothing
reaches the queue: a frame already encoded is dropped by `cancel_background`, with no flush. A frame skipped in the
foreground does submit an empty batch, so staged writes don't pile up.

Returning makes a new window and surface under a new epoch. Time away never enters the world's clock.

## Rotation

- **The picture covers the whole window**, `outer_size` in winit's terms. `inner_size` is the safe area on iOS, and
  using it stretched the picture. The game gets the safe area separately, for its interface.
- **The scene and the surface change size together** (`resize_scene_surface_if`), once no submitted frame is pending.
  Resizing only the last pass put the old picture between bars. Stretching or cropping it would hide the mistake.
- **Nothing is encoded at the old size meanwhile.** The epoch changes at once, and the world keeps ticking.
- **The layer keeps the picture's shape** during UIKit's animation (`resizeAspect`). The default squeezed it.
- The vertical field of view stays the same, so turning the phone shows more to the sides and not a zoom.
- GPU timings are never requested here. Collecting them would keep old-size frames pending and delay the resize.

## Losing the graphics device

Recovery is automatic, one attempt at a time. A world on its own lane keeps running. An SDK game's world stands still,
because main sends no frames until the device is back, and then catches up or drops the gap as [on the
Mac](../PLATFORM-RUNTIME-MAC/DESIGN.md#losing-the-graphics-device). The render owner opens a device from the same
recipe, prepares the renderer beside the dead one, fits it again if the phone turned meanwhile, and publishes inside a
lease section. In the background, or with no surface, recovery waits, and a wait is not a failure. After three failures
in a row, with no pause between them, the app ends (`RECOVER_ATTEMPTS`).

If a drawable was held when the device died, the window is replaced as well. wgpu can't hand back a drawable whose
device is gone, so the old surface would refuse every later acquire. An error that follows a loss is assumed to be this
case.

## Changing scene

A `SceneRequest` from the app's URL handler can replace the scene. `src/ios/render/replace.rs` prepares the new one
while the old one still draws, and swaps them under a live lease. The new world starts with the player's pause choice
kept. If the swap must wait, the game may be asked to prepare the same request again, so `prepare` must not use it up.

## Touch

The interface gets a touch first when it wants one. What it passes on goes to `src/ios_gesture.rs`, a stick under one
finger: 80 points for full travel, a tenth of that ignored in the middle, and eighth steps between. Late touches from a
window that was just replaced are counted and dropped. An SDK game has no use for the stick: its touches all go through
its interface, which also draws its touch buttons.

## Packaging

- `thrum run --ios` builds and starts a game in a booted simulator (`tools/thrum-cli/src/launch/ios.rs`).
- `thrum export --ios` writes an Xcode project with a library for the simulator and one for a device
  (`tools/thrum-cli/src/export/ios.rs`). A device needs the maker's own signing team.
- `ios/build-simulator.sh` packages the engine's own examples, `examples/v1-game-ios` and
  `examples/crowd-2d-status-ios`, from the shared `main.swift` and each app's `application.swift`.

`Info.plist` must name `ThrumSceneDelegate`, or no window joins a scene. It must set
`CADisableMinimumFrameDurationOnPhone`, or iOS caps the app at 60 Hz.

The SDK carries its own copy of the Swift bridge, `tools/thrum-cli/support/ios-main.swift`, with the application part
added. Change both.

## Proving it

`MobileOptions::witness` turns on a record that the shell writes to the app's temporary folder (`src/ios/witness.rs`),
and commands sent as Darwin notifications. Ordinary apps have neither. Opening a URL was tried as the trigger and
rejected, because iOS asks the player to confirm. `simctl` can't touch the screen, so touch proofs go through XCUITest
or a scripted gesture in the app.

## Known limits

- **No device measurement exists.** Speed, heat and 120 Hz delivery are unknown.
- **Frame threads keep the default scheduling class.** The Mac raises its own
  ([frame threads](../PLATFORM-RUNTIME-MAC/DESIGN.md#frame-threads)); this shell doesn't.
- **Standard brightness only.** The shell reads the screen's headroom, but only the witness uses it.
- **The quality governor is blind.** An SDK 3D game starts one on a phone that has the Apple recipe, but this shell
  feeds it no display rate, heat or GPU time, so it can't react.
