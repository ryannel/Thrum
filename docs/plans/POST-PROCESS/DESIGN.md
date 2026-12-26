# Bloom, the exposure meter and the display curve

This module is the last step between the lit scene and the screen. It spreads a soft glow round bright things, and it turns
scene light of any brightness into colours a display can show. Every new 3D scene gets both from the standard look, so a
maker sees a finished picture before setting anything.

Paths are inside `crates/thrum-render/src/`, and a bare file name is in `synthetic/`. [ATMOSPHERE](../ATMOSPHERE/DESIGN.md#exposure)
explains what the exposure meter reads and [APPLE-PRESENTATION](../APPLE-PRESENTATION/DESIGN.md) how a display with extra
brightness is driven. [The lighting decision](../../design/decisions/LIGHTING-AND-CAMERA.md) says why effects of the lens are
kept apart from effects of the light.

## The shape

```text
reconstruction -> effects drawn before tone -> display pass: glow, exposure, curve, encoding -> interface
                                            \-> bloom's smaller images -^
```

| Part | What it is | Where |
|---|---|---|
| `Look` | Every choice of how a scene is drawn, as one value | `look.rs` |
| `CameraChainRequest` | Which camera stages to prepare: bloom and the eye | `capabilities.rs` |
| `CameraEffects` | Their strengths, which may change every frame | `capabilities.rs` |
| The bloom passes | A chain of smaller images and back | `camera_bloom.rs`, `camera_bloom.wgsl` |
| The glow | What the display pass adds of it | `display/glow.wgsl`, `camera_bloom/source.wgsl` |
| The eye | An exposure that follows how bright the picture is | `camera_eye.rs`, `camera_eye.wgsl` |
| `SdrToneMap` | The curve, chosen for each view | `display.rs`, `display/` |

A stage is prepared with the scene and its strength is a number for each view. Setting a strength for a stage that was not
prepared is refused (`UnpreparedCameraStage`). A scene that names no stage has no extra pass or image, and draws the same
bytes as before the stage existed. That is held by `off_creates_nothing_and_matches_bytes…` in `tests/camera_bloom_gpu.rs`.

A new stage starts in `CameraStage` and its request, effects and selection in `capabilities.rs`. It then needs a pass key
(`pass_key.rs`), a place in the frame (`preparation.rs`, `scene_graph.rs`, `target.rs`) and a field in `Look`. Two effects
read the image before the chain: effects drawn before tone (`after_opaque.rs`) and the traced reflection view
(`raytrace/hit_radiance.rs`). `before_chain` finds it for both and knows
only bloom, so teach it a new first stage, or the frame fails with `GraphPassMismatch`.

Bloom keeps nothing between frames. The exposure sample belongs to the view and stays on the GPU. The curve has no state.

## Decisions that bind

### The camera works on the reconstructed picture

Bloom runs after reconstruction, at output size, on scene-linear colour. Before it, at render size, it would be cheaper. But
its glow would enter the history without motion of its own, and each reconstructor would treat it differently.

**An effect drawn before tone lands before the first camera stage** (`before_chain` in `camera_bloom.rs`). A muzzle flash then
blooms like the rest of the picture. Drawing it on the display pass's input lost, because with bloom on that is not the image
the pass declared.

### Bloom has no threshold and adds no light

The picture is filtered down through up to eight halvings and back up, after Jimenez 2014. Each pixel trades the light the chain
took from it for the light the chain brings back. So the total light stays the same, and an even wall looks the same with bloom
on. A threshold lost: small highlights flicker as they cross it.

- **Every level has an equal share.** Weights that favoured the widest levels turned the glow into haze.
- **A single texel's light is limited to 800 times white before it is averaged** (`GLOW_SOURCE_LIMIT`). The Sun is stored
  thousands of times brighter than white. Without the limit it became a flat white plate, and highlights a few texels wide
  pulsed.
- **The first pass halves the picture with four filtered reads,** and reads texel by texel only where one of them is
  bright, because filtering averages before the limit can act.
- **The display pass adds the glow.** A pass of its own read the whole picture and wrote it again, which at full screen
  took longer than all the smaller images.

### One curve for every display

`SdrToneMap::Standard` (`display/standard.wgsl`) is the curve of a new scene. Middle grey lands on 118 of 255 and a sunlit
white near 235. The older `NeutralHighlights` and `Filmic` put grey near 97, and new scenes looked dull with them.

- **Deep shadows keep the scene's own value,** so night stays as dark as the meter made it.
- **A display's extra brightness reaches only the shoulder,** which starts a stop and a half above grey. Below that, a normal
  capture and a bright panel show the same picture. Changing curve with the display lost, because a reviewer of captures would
  never see what the panel shows.
- **The last twentieth of the range is kept for very bright light.** Otherwise a bright cloud and the Sun are one flat white.
- **Hue is kept** by reducing colour at a constant luminance.
- **Local tone mapping was rejected.** It can hide a fault in the lighting.

The other curves stay, because reference scenes name them. `SdrToneMap`'s own default is the oldest, Reinhard. A host
that builds a `SyntheticView` by hand gets that unless it uses a `Look`.

### Defaults live in one value

`Look::standard()` is what a new scene gets, and `Look::reference()` is the bare picture for tests that compare bytes. A host
passes its scene through `hardware_requests`, `request`, `dress` and `light`. When each host copied the settings by hand, they
drifted apart.

**Changing the standard look must not move a reference scene,** so a reference scene names every setting it depends on. See
[reference pictures](../ARCHITECTURE.md#reference-pictures).

**The standard meter also looks at the Sun when it is low** (`with_sun_facing_meter`). The plain meter reads level ground. At a
low Sun a wall facing it is several times brighter and clipped to white. Above 30 degrees nothing changes. The meter does not
see lamps, so the option that opens the exposure to starlight is not in the standard: a lamplit scene went white with it.

**What a game asks for comes after the meter's limits** (`meter_daylight` in `thrum-app`). The meter adapts between EV −2 and
18, and the lens, the look and the player's brightness are then added, stop for stop. With them inside the limits a blink
in sunlight stopped at a fifteenth of the light.

**The eye reads the picture**, for a scene that asks for it, as every SDK 3D game does. It leaves the meter's answer alone
within a stop and follows the picture wholly from three, both under a roof and among lamps. Both share one rule
(`exposure_light.wgsl`). What [a sky drawn brighter than it is](../ATMOSPHERE/DESIGN.md#the-sky-as-it-is-seen) adds to a bright
reading is taken off first, or that sky would darken the ground under it. After a cut it corrects the exposure of the picture it has just read, so nothing flashes.

## Rules

- Bloom's strength is 0 to 1. The standard is 0.05: a glow beside a highlight and no haze.
- A 2D scene is refused a camera stage (`SpriteCameraChain`).
- The curve's guard is `crates/thrum-render/tests/edr_transform/`. It draws both the normal and the bright-display path: a grey
  ramp never turns back, grey and white land on their codes, headroom changes nothing below the shoulder, and no channel
  leaves the display's range.
- Mirrors and other secondary views have no camera stages.

## Known limits

- **Bloom, the eye and the lens are the only camera effects.** The lens darkens the edges, parts the colours, bends and
  grains, in the display pass itself (`synthetic/display/lens.rs`). There is no depth of field, motion blur or colour
  grade, and a game cannot add a full-screen stage that reads the picture. If they are built, they go in this order: depth
  of field, motion blur, bloom, the game's own stage, then lens and grade ahead of the curve. Blur goes before bloom so
  that a streaked highlight glows. A grade works on scene light in a log encoding, because a grade after the curve has no
  fixed white on a bright display.
- **`Look::standard()` has no eye**, so in an engine scene walking from sunlight into a dark room does not open the exposure.
  The SDK adds it.
- Bloom's cost follows the output's size and nothing in the scene. Turn it off to compare.
