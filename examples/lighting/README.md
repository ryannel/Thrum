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
