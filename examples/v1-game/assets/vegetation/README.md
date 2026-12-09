# Walking-height vegetation proving ground

The wind-bent conifer and understory are the WP1 specimen. The cutout crown and geometry crown
share a woody scaffold, the source outlines of each spray and the same rooted instances.
The portable texture profile keeps the two targets' masks and alpha content identical.

From the repo root, on Mac:

```sh
cargo build --locked --offline --release -p v1-game -p thrum-cook --features v1-game/proving
mkdir -p tmp/vegetation
python3 -B examples/v1-game/assets/forest-crowns-source/restore.py --checkpoint . \
  --cooker target/release/thrum-cook --target mac-metal --output tmp/vegetation/mac
THRUM_SCENE=vegetation THRUM_ASSET_STORE=tmp/vegetation/mac/store target/release/v1-game
```

Set `THRUM_VEGETATION_PATH` to `geometry`, `cutout` (default), or `off`, and
`THRUM_VEGETATION_WIND` to `still` or `crosswind` (default). The native view and the Chrome
page use the same camera and cooked configuration. For Chrome, restore the pinned store using
`--target chrome-webgpu`, serve the staged sources with the cooker in watch/serve mode, serve
the built V1 page and open
`/?scene=vegetation&assets=<cooker-origin>&foliage=cutout&wind=crosswind`.

[The target proof driver](../../../../scripts/prove_vegetation_stand.py) records fixed submitted
images and elapsed orbits, with an independent, capture-disabled cost arm. For WP2's bank-to-ridge
canopy, overlook edits, basin mirror and four-workload cost comparison,
[the ridge proof driver](../../../../scripts/prove_vegetation_ridge.py) drives both targets against
the pinned WP2 plant family store. See the module log and proof record for the exact invocation and
device scope.

The ground, understory and planting layout are retained cook inputs. The background conifer
can be rebaked from its transparent master with
`python3 examples/v1-game/assets/vegetation-source/bake_specimen.py` (requires FFmpeg).
The [walking crown recipe](../forest-crowns-source/) restores the close spruce and shoulder fir.
The older stand generator provides the shared mesh and texture writers and regenerates
the initial study, not the selected crown or the composed planting layout.
See [specimen provenance](../../../../docs/provenance/VEGETATION.md).
