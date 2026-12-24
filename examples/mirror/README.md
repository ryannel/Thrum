# Mirror pool

`./dev scene examples/mirror` cooks the assets and opens the scene on macOS. The controls set eye height,
look-down angle, pan, orbit, and the Sun's elevation and azimuth. The moving beacon follows the scene's
presentation clock. The pool asks for one full-size secondary view, then combines the reflected scenery
with the air from the pool to the real camera.

`./dev scene examples/mirror --web` serves the same authored scene and material on hardware Chrome.
The [secondary view author guide](../../docs/EFFECTS.md#secondary-views) describes the runtime
controls, including their ranges and what part of the draw each changes.

The tower, rock and white texel are copied from the [lighthouse example](../lighthouse/README.md).
Run `python3 examples/mirror/generate_meshes.py` to regenerate the post, bank, ground and hill.
The water is 250 m above sea level. The far bank rises from the waterline so its surface, including
the light around the lamp and the shadows of nearby objects, is visible in both views.
The [scene material hook](material.wgsl) paints the tower and lamp.

## Look at it without a window

`thrum mcp` opens the scene off-screen, moves its controls, steps the beacon's clock and takes pictures
([engine scenes](../../docs/ENGINE-SCENES.md#ask-a-running-scene)). `frame_costs` gives the time of the pool's
surface under `pool`, and `pixel` says what lights a point. The scene has no launch options.

`scripts/check_mirror_browser.mjs` records the same poses in hardware Chrome, and `package_browser_inspection.py` turns
a run into lossless stills and movies.
