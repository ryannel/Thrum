# Walking-height vegetation proving ground

The wind-bent conifer and understory are the WP1 specimen. The cutout crown and geometry crown
share a woody scaffold, the source outlines of each spray and the same rooted instances.
The portable texture profile keeps the two targets' masks and alpha content identical.

From the repo root, on Mac:

```sh
cargo build --locked --offline -p v1-game -p thrum-cook --features v1-game/proving
target/debug/thrum-cook cook examples/v1-game/assets/vegetation tmp/vegetation-store
THRUM_SCENE=vegetation THRUM_ASSET_STORE=tmp/vegetation-store target/debug/v1-game
```

Set `THRUM_VEGETATION_PATH` to `geometry`, `cutout` (default), or `off`, and
`THRUM_VEGETATION_WIND` to `still` or `crosswind` (default). The native view and the Chrome
page use the same camera and cooked configuration. In Chrome, serve the source with the cooker
in watch/serve mode, serve the built V1 page and open
`/?scene=vegetation&assets=<cooker-origin>&foliage=cutout&wind=crosswind`.

[The target proof driver](../../../../scripts/prove_vegetation_stand.py) records fixed submitted
images and elapsed orbits, with an independent, capture-disabled cost arm. See the module log and
proof record for the exact invocation and device scope.

The ground, understory and planting layout are retained cook inputs. The selected conifer
can be rebaked from its transparent master with
`python3 examples/v1-game/assets/vegetation-source/bake_specimen.py` (requires FFmpeg).
The older stand generator provides the shared mesh and texture writers and regenerates
the initial study, not the selected crown or the composed planting layout.
See [specimen provenance](../../../../docs/provenance/VEGETATION.md).
