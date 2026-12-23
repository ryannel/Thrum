# Lighting courtyard

`./dev scene examples/lighting` cooks the assets and opens the scene on macOS; add `--web` for hardware Chrome.
A tall white wall shades a courtyard whose east side is a red wall and a grey wall of the same brightness. At
the north end a roofed room opens through a doorway in a 0.2 m wall, under a porch roof. A crate stands in the
courtyard and a block walks along it. The controls move the eye and the Sun.

The scene asks for screen-space ambient occlusion and the screen-space bounce (`LIGHTING` WP1).
`THRUM_LIGHTING_GI=off` on the Mac, or `?gi=off` in Chrome, keeps the occlusion and turns the bounce off.
Run `python3 examples/lighting/generate_meshes.py` to regenerate the boxes and ground.

## Submitted Metal inspection

```sh
cargo build --locked --offline --release -p lighting-scene -p thrum-cook
target/release/thrum-cook cook examples/lighting/assets tmp/lighting/store
python3 "$ORCHESTRATE_LOOP" lock gpu --worktree . -- env THRUM_ASSET_STORE=tmp/lighting/store \
  THRUM_LIGHTING_INSPECT=tmp/lighting/run target/release/lighting-scene
python3 examples/lighting/package_inspection.py tmp/lighting/run tmp/lighting/review
```

The driver renders 1920×1080 T2 submissions: four views at noon and at a low Sun with the bounce off and
on, each after 40 settling frames, and a realtime walk past the red wall that turns away from it. The packet
holds lossless PNGs, off|on pairs, native-size crops and a lossless movie with submitted frame spacing.

## Chrome and cost records

Run `node examples/lighting/chrome.mjs tmp/lighting/web` under the Chrome lock. Use
`python3 examples/lighting/package_inspection.py tmp/lighting/web tmp/lighting/web-review` for the
same comparisons as on Metal. The fixed views hold the moving block at its midpoint. The realtime
walk restores full travel.

Build the proving ground's release example `lighting_cost` and run
`python3 scripts/lighting_cost.py record mac-metal --valley STORE --exit EXIT_STORE` under the GPU lock.
The executable also accepts `--all` after the parameter file to report every timed pass.
For Chrome, use the proving ground's web build and a pinned exit route with a held camera.
Run `python3 scripts/lighting_browser_cost.py --web WEB --exit-source SOURCE --exit-route ROUTE --output RUN`
under the Chrome lock. Keep RUN/record.json as cost-chrome-webgpu.json with the investigations
of any changes over 25% beside it. Both targets use the same check in scripts/lighting_cost.py.

## Gloss row

`THRUM_LIGHTING_JOURNEY=gloss` (`?journey=gloss` in Chrome) shows seven metal spheres from glossy to fully
rough under the open sky, and `gloss-cloud` the same under broken cloud. Each sphere reads one level of the
sky's reflection. `THRUM_GLOSS_INSPECT=RUN` captures it on the Mac (`THRUM_GLOSS_SKY=clear` or `cloud` for one sky) and
`node examples/lighting/gloss_chrome.mjs RUN` in Chrome, with both settings of the
`atmosphere.reflection filter` quality control. `python3 examples/lighting/package_gloss.py RUN REVIEW` puts the
original filter above the filtered chain in each still and movie.
`python3 scripts/atmosphere_reflection_cost.py build OUTPUT`, then `measure OUTPUT`, times both settings on matched
refreshes of the valley route on Metal.
