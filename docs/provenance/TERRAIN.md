# Forest valley terrain source

The bare terrain uses repository-authored procedural relief and albedo, with no imported imagery or model. The two
approaches are authored in world metres. The checked-in source is
[shape.py](../../examples/v1-game/assets/forest-terrain/shape.py) and
[generate.py](../../examples/v1-game/assets/forest-terrain/generate.py). The generated source manifest hashes both
scripts and the separate fine-ground packet. All levels retain the full tile perimeter and the fine channel and bank
triangles. Main-view changes of level do not move those boundaries. The aggregate manifest binds the scene, level
product names, texture names, fine ground and saved approaches to one cooked publication.

From the repository root, create a new scratch delivery:

```sh
cargo build --release --locked --offline -p thrum-cook -p v1-game
python3 examples/v1-game/assets/forest-terrain/generate.py tmp/forest
target/release/thrum-cook cook tmp/forest/assets tmp/forest-store --final
python3 scripts/forest_terrain.py tmp/forest tmp/forest-store
THRUM_SCENE=forest THRUM_FOREST_BINDING=tmp/forest THRUM_ASSET_STORE=tmp/forest-store target/release/v1-game
```

The launch default is the open bank. Set `THRUM_FOREST_APPROACH=shoulder-opening` to start at the shoulder approach.
For T2 playback pass the corresponding generated route JSON to `scripts/capture_v1_runtime.py --case forest-route`
or `scripts/capture_v1_browser.mjs --scene forest`. A browser scene can also open a static view using
`?scene=forest&assets=<pinned-store-origin>&forest-binding=<binding-directory-URL>&approach=open-bank`.
The forest attachment does not follow watcher updates. Regenerate and rebind the complete set when an authored
height, texture, source patch or route changes.

For the proof binaries use `cargo build --release --locked --offline -p v1-game --features proving`
and `sh examples/v1-game/web/build.sh --proving`. The two moving inputs are
`open-bank.json` and `shoulder-opening.json`. To produce the three held inputs from those same keys,
repeat the binding command with `--fixed-views tmp/forest-fixed`. The native fixed capture runs
`--case forest-route --mode fixed`, and the Chrome run uses `--scene forest --mode fixed` with
`--forest-binding tmp/forest --forest-store tmp/forest-store --route-file <held-input>`.
Both use the 1280 × 720 output and portable TAAU. For realtime motion, pass the moving inputs instead.
Native captures of this binding set `THRUM_FOREST_BINDING` and `THRUM_FOREST_APPROACH` before launch.
To retain exact submitted images and elapsed playback from a verified T2 run, use
`python3 scripts/archive_forest_terrain.py <target> <bank|ridge|fixed> <capture> <evidence-folder>`.

The finished binding is for the bare terrain. It does not claim WP2's dressed materials, water support, planting
and drainage inputs, or SHOWCASE's full-display refresh.

Use `cargo run --release --locked --offline -p v1-game --example forest_receipt -- tmp/forest tmp/forest-store`
to size distinct source products and check the exported collision. The two platforms resolve the same
cooked manifest, not necessarily the same texture format. The sizing receipt counts each mesh and
resolved texture once, the per-placement material/instance records and fallback texels, the ring's
reserved chunks and the temporary CPU range table payload. Source-file/mapping bytes and process RSS
are separate from that logical cooked-draw account. The capture-off records are reconciled by
`python3 scripts/route_cost_terrain.py record WP1 mac-metal --bank BANK --ridge RIDGE` and the same command with
`chrome-webgpu`. The done-when entry point in the shared evidence folder calls this verifier with `check`.
