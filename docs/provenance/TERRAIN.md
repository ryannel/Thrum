# Forest valley terrain source

The bare terrain combines a survey-derived mountain backdrop with an authored riverbed, banks and shoulder.
The saved approaches remain in authored world metres. The terrain imports no model.
The selected source files are [shape.py](../../examples/v1-game/assets/forest-terrain/shape.py),
[generate.py](../../examples/v1-game/assets/forest-terrain/generate.py),
[detail.py](../../examples/v1-game/assets/forest-terrain/detail.py), the
[compact survey relief](../../examples/v1-game/assets/forest-terrain/survey-relief.u16.zlib),
[world-scale surface material](../../examples/v1-game/assets/forest-terrain/surface.wgsl), the
[rock-face detail source](../../examples/v1-game/assets/forest-terrain/rock-face-detail.gray.zlib) and
the deterministically baked [rock-relief shading normal](../../examples/v1-game/assets/forest-terrain/rock-relief.linear.png).
The source manifest hashes all retained sources and the separate fine-ground packet. All levels retain the full tile
perimeter and fine channel and bank triangles. The aggregate manifest binds the scene, level products,
textures, source material, fine ground and saved approaches to one cooked publication.

The survey is public-domain U.S. Geological Survey 3D Elevation Program (3DEP) data, not a tracing of
Horizon. The [USGS 3DEP catalogue](https://data.usgs.gov/datacatalog/data/USGS%3A77ae0551-c61e-4979-aedd-d797abdcde0e)
states the licence. The [National Map elevation image service](https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer)
supplied a float32 TIFF on 5 December 2026. Its UTM 11N bounding box was
`267000,4176000,279000,4186000`, sampled bilinearly at 8 m as a 1500 × 1250 image.
The TIFF SHA-256 was `5016393fefe15e93c7bd8ea376ef478eca413ae4c7f70f5290cdda5238b2ecae`.
Map services and data available from U.S. Geological Survey, National Geospatial Program.

The checked-in relief is the retainable source, so cooking needs no network or TIFF tool.
Its SHA-256 is `07e7f614896c76771124a44a3b8d4ca83e494967bc664eade9c359a5d551e60b`.
It stores a zlib-compressed 513 × 769 survey window of little-endian unsigned 16-bit heights
at 1/16 authored metre, independent of the runtime tile grid.
For each authored 2 m grid point `(x,z)`, the import sampled easting
`268500 + 5.1 × (sin(15°) × x − cos(15°) × z)` and northing
`4178470 − 5.1 × (cos(15°) × x + sin(15°) × z)`.
It used pixel-centred bilinear interpolation, clamping the input border. Heights subtract
1200 survey metres, clamp at zero, divide by 5.1 and round to the nearest 1/16 authored metre.
The source blend fades the survey into the local, authored riverbed and shoulder.
Three offset relief bands sit behind the bend. The middle and back ridges cross the view
at different distances, and the headwall extends the valley north to hold a broader
skyline behind both. The ridges use continuous, resampled windows of the same survey,
with asymmetric talus aprons and shifted crests. They are part of the continuous height
field, not sky scenery.

The surface keeps the cooked tile's broad colour variation and adds world-space variation
at two walking scales and a broader cliff-only mineral band, tapered by pixel footprint.
This follows the production distinction
between ground composition and walking-scale surface detail in
[Horizon Forbidden West's terrain materials](https://tomjacobs101.artstation.com/projects/PeBY5Z).
[Far Cry 5's terrain rendering talk](https://media.gdcvault.com/gdc2018/presentations/TerrainRenderingFarCry5.pdf#page=96)
shows why a single projected texture stretches on cliffs and why one detail scale repeats in distant views.
Here three-dimensional grain gives steep faces the same sampling density as flat ground without another
texture fetch or a change to the fine triangles.

The cook bakes a slope-weighted blend of two height-aligned side projections of
[Poly Haven Rock Face 03](https://polyhaven.com/a/rock_face_03), photographed by Dario Barresi and
processed by Rico Cilliers under CC0, into the existing tile albedo. Its diffuse and ambient-occlusion
1K JPGs have SHA-256 `ea48e0e47ad42c8bd312476178b1248ec66f0eb19156a26a1c222f2a40caaf2d` and
`be3536db0cf69c950fff97a196310f486cef8b23d16e6eb48743a58fadef0917`.
FFmpeg area-resampled the inputs to 128 × 128 grayscale. The retained grayscale raster encodes the
rounded and clamped sum of 128, 1.5 times the diffuse's deviation from its mean, and 0.4 times the
occlusion's deviation from its mean. Its zlib file hash is
`f8e03853716f765cc168a3a6f15be1ec783971150075efab5f6d56d231f1cc09`.
[detail.py](../../examples/v1-game/assets/forest-terrain/detail.py) deterministically bakes
`rock-relief.linear.png` (256 × 256 linear RGB, periodic at 4.6 m repeat, SHA-256
`0ec164dc96f0707ea8a5206cc75712f518830f80298519b8caae8e96d550049e`) from isotropic domain-warped
fractured rock facets and that same CC0 rock-face raster for COOKED-DRAW's slope-aligned shading normal.
This is a bare cliff detail source. It is not the dressed bank kit in WP2.

From the repository root, create a new scratch delivery for WP1 (bare terrain):

```sh
cargo build --release --locked --offline -p thrum-cook -p v1-game
python3 examples/v1-game/assets/forest-terrain/generate.py tmp/forest
target/release/thrum-cook cook tmp/forest/assets tmp/forest-store --final
python3 scripts/forest_terrain.py tmp/forest tmp/forest-store
THRUM_SCENE=forest THRUM_FOREST_BINDING=tmp/forest THRUM_ASSET_STORE=tmp/forest-store target/release/v1-game
```

For WP2 (dressed riverbank, running river, planting mask and drainage fields), restore the accepted
`FOREST-ASSETS WP1` riverbank kit via `examples/v1-game/assets/riverbank-kit-source/stage.py`, generate
with `--bank-kit`, solve `river.bin` on the aligned 1.0 m bed lattice, and cook with the dev preset
(no `--final`, matching `stage.py`'s `delivery.json` cooked product hashes bit-for-bit):

```sh
python3 examples/v1-game/assets/riverbank-kit-source/stage.py --library /Users/ryannel/Workspace/asset-library --staging tmp/riverbank-kit --cooker target/release/thrum-cook
python3 examples/v1-game/assets/forest-terrain/generate.py tmp/forest --bank-kit tmp/riverbank-kit
cargo run --release --locked --offline -p v1-game --example solve_forest_river -- tmp/forest
target/release/thrum-cook cook tmp/forest/assets tmp/forest-store
python3 scripts/forest_terrain.py tmp/forest tmp/forest-store --fixed-views tmp/forest-fixed
```

The launch default is the open bank. Set `THRUM_FOREST_APPROACH=shoulder-opening` to start at the shoulder approach.
For T2 playback pass the corresponding generated route JSON to `scripts/capture_v1_runtime.py --case forest-route`
or `scripts/capture_v1_browser.mjs --scene forest`. A browser scene can also open a static view using
`?scene=forest&assets=<pinned-store-origin>&forest-binding=<binding-directory-URL>&approach=open-bank`.
The forest attachment does not follow watcher updates. Regenerate and rebind the complete set when an authored
height, texture, source patch or route changes.

For the proof binaries use `cargo build --release --locked --offline -p v1-game --features proving`
and `sh examples/v1-game/web/build.sh --proving`. The two moving inputs are
`open-bank.json` and `shoulder-opening.json`. To produce the held inputs from those same keys,
repeat the binding command with `--fixed-views tmp/forest-fixed`. The native fixed capture runs
`--case forest-route --mode fixed`, and the Chrome run uses `--scene forest --mode fixed` with
`--forest-binding tmp/forest --forest-store tmp/forest-store --route-file <held-input>`.
Both use the 1280 × 720 output and portable TAAU. For realtime motion, pass the moving inputs instead.
Native captures of this binding set `THRUM_FOREST_BINDING` and `THRUM_FOREST_APPROACH` before launch.
To retain exact submitted images and elapsed playback from a verified T2 run, use
`python3 scripts/archive_forest_terrain.py <target> <bank|ridge|fixed> <capture> <evidence-folder>`
(for `mac-metal`, capture with `THRUM_CAPTURE_ENCODING=raw --verify-only` so `frames.rgba` is
written directly; default `capture_v1_runtime.py` writes `frames.zst`).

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
