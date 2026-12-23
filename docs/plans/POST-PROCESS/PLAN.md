# POST-PROCESS plan

What the camera does to the picture after it is drawn: bloom, depth of field, motion blur, exposure that adapts
to the scene, a colour grade, vignette and chromatic aberration. [Design](DESIGN.md) ·
[done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-14-lighting-and-the-camera-as-one-design)

Before any work package, read [the chain and its order](DESIGN.md#the-chain-and-its-order),
[Shared files and exact baselines](DESIGN.md#shared-files-and-exact-baselines) and
[the seam rulings for track 14](../ARCHITECTURE.md#seam-rulings-for-track-14). Each work package adds its
stage's request and values to the sky kit by ruling 6, and its records set them through it.

## Open for the user

- Assumption: nothing here is on by default but the curve, which WP7 makes every new 3D scene's if its trial picks one. A scene names the stages it will use and a game sets their values, and whether the showcase turns any on is decided after WP6's record.
- Assumption: every camera effect runs after MetalFX or TAAU, on the full-size picture, as Unreal and Unity run theirs. It costs more than blurring the smaller picture and keeps reconstruction clean.
- Assumption: aperture and shutter shape blur and never brightness. Exposure stays the meter's.
- Assumption: a game chooses what is in focus and blends its own looks between places. The engine has no post-process volumes and no autofocus.
- Assumption: lens dirt, flares and sharpening are not planned, because nobody asked. Lens distortion, film grain and a game's own full-screen stage are WP9, for River Gun, after the first release.
- Assumption: a 2D scene gets bloom, the grade and the lens stage when a 2D game asks, through `RENDER-2D`.
- Assumption: a grade is given as named controls or a table of numbers. Authored LUT files through the cooker wait for a game to ask.

## WP1 Bright things glow: the Sun's glitter, a lamp at dusk and a hot highlight spread a soft bloom, on the Mac and in Chrome

Puts the chain in the frame. The display pass changes only in which image it reads: its shader text is held for
WP7. Build on a `main` that has the Codex session's filmic response, which changes `synthetic/display.rs` and
`crates/thrum-app/src/sky.rs`. [The lighting example](../LIGHTING/DESIGN.md#proof-and-builder-handoff) is
`LIGHTING` WP1's; add the lamp to it if it has none.

## WP7 The picture keeps its contrast and its whites on an ordinary screen and on a brighter one

For the first release. Take the trial before writing the new curve, and follow [the one rule](DESIGN.md#one-curve-for-every-display-wp7):
a pick and a drop both finish the work package. The `display_curve` guard lands either way. It carries the joint judgement of the release's four picture changes, so build it once
`LIGHTING` WP19 and `ATMOSPHERE` WP33 are finished, whichever way their own trials went.

## WP4 Walking from sunlight into a room the picture is dark at first and comes up, and walking out it is dazzling and settles, on the Mac and in Chrome

Reopened 22 December 2026 for the first release, where the forest goes nearly black under an open sky. After WP7.
`ATMOSPHERE`'s [overcast adaptation](../ATMOSPHERE/DESIGN.md#adapting-to-an-overcast-sky) is the incident
meter's and must come through unchanged.

## WP8 A game's own flash or smoke, drawn over the picture, glows with bloom instead of stopping the first frame

A defect River Gun found, and later than the first release: River Bend and the two demos draw nothing before tone. [The cause and the rule](DESIGN.md#what-a-game-draws-in-the-chain-wp8-and-wp9)
were read in the code, not run, so reproduce it first. It stands ahead of WP2 and WP3, which put more stages between the two images.

## WP2 The subject is sharp and what is far behind or close in front of it is soft, from a lens's focus distance and aperture, on the Mac and in Chrome

[The lighting example](../LIGHTING/DESIGN.md#proof-and-builder-handoff) has no posts. Add a row of three, near,
middle and far, placed so the lamp and the metal sphere's highlight are seen behind them. `LIGHTING` WP3
builds beside this work package and edits the same example for its leaf cards and cloth panel: add the posts
as new objects, move nothing the example has, and take `main` before the capture pass.

## WP3 Fast things streak along their path and what the camera follows stays sharp, on the Mac and in Chrome

## WP5 A game gives its picture a colour grade, a vignette and a trace of colour fringing, and with none of them the picture is byte for byte what it was

Parked: later than the first release. The display's two device
cases that compare the attachment with an f64 implementation show how a tone response is held; extend them.

## WP9 A game bends its picture like a small wide lens, lays grain over it, and adds one full-screen stage of its own

## WP6 A person turns blur and bloom down or off for their machine, the whole camera is seen together, and what it costs is on record

Parked with WP5, which it follows.
