# Engine scenes

An engine scene is written against the engine's own crates rather than [the public SDK](sdk/README.md). The starter, the
proving ground and the water and sky scenes are engine scenes. Make a game with the SDK; write an engine scene when you are
working on the engine and the SDK does not reach the feature yet.

**Start from the starter.** `./dev starter` cooks its assets, watches them and opens a lit scene, and `./dev scene <folder>`
does the same for a copy. Add `--web` to build the same source for Chrome. The
[starter's README](../examples/starter/README.md) covers placing meshes, bringing your own, parameters, materials and how to
read the frame profiler. Its scene is about 40 lines on the sky kit, `thrum_app::sky`.

## Live cooked assets

The starter commands above already watch the scene's asset directory. For the authored V1 valley, make an editable
copy and run the watcher from the repository root. Keep this terminal open while you edit.

```sh
mkdir -p tmp/my-valley
cp -R examples/v1-game/assets/showcase tmp/my-valley/source
cargo run --locked --offline -p thrum-cook -- watch tmp/my-valley/source tmp/my-valley/store --serve 127.0.0.1:7878
```

Once the watcher reports its first publication, launch the Mac valley in a second terminal.

```sh
THRUM_ASSET_STORE=tmp/my-valley/store THRUM_SCENE=valley THRUM_VALLEY_MESHES=on \
  THRUM_ROUTE_OVERLAY=proof THRUM_RECONSTRUCTION=taau cargo run --locked --offline --release -p v1-game
```

For Chrome, install the Wasm tools from the [starter's web setup](../examples/starter/README.md), then build
and serve V1.

```sh
sh examples/v1-game/web/build.sh
python3 -m http.server 8765 --bind 127.0.0.1 --directory target/v1-game-web
```

Open `http://127.0.0.1:8765/?assets=http%3A%2F%2F127.0.0.1%3A7878&meshes=on&reconstruction=taau`
in Chrome with hardware WebGPU.

Save `ground.png`, or export `rock.gltf` and its buffer, under `tmp/my-valley/source`. The watcher treats file notices
as hints and also sweeps the source tree. It hashes changed inputs, cooks affected products, then replaces `HEAD`
with the new manifest pointer. Mac maps the products and Chrome fetches and verifies the changed content addresses.
Each running host stages copies across frames and keeps the previous set drawing until every reader can switch
in the same submitted frame.

If an image or mesh fails to import, check the watcher's terminal for the asset name and reason. If the game
cannot use a cooked product, check its cooked-content diagnostics. The affected product keeps its last good version.
Correct the named file and save again. A multi-file save can produce a valid intermediate preview, such as a changed
glTF using the previous buffer. That preview can stay on screen until the remaining file arrives. Once the save
finishes, the products match a fresh cook of those finished inputs. The working-file preview feeds presentation only.

For a module integrating cooked content, use these public entry points.

- **Placements.** Build a `CookedConfig::new(source, meshes)` with `MeshPlacement::model(name)` for each model that
  wears its own glTF materials, or `MeshPlacement::new(mesh_name, texture_name)` for a mesh dressed in textures you
  name. Use the source-relative names without extensions and assign transforms in world metres. Construct
  `CookedAssets` once and attach it as a `SceneContribution` on the host.
- **Entity meshes.** Prepare `CookedRows::from_store` or `CookedRows::from_generation` with one source name per row,
  including repeated names where rows share a product. Assign each entity slot a stable row choice,
  build `selection` from those choices, and prepare the host with those rows. Pass the same rows to
  `CookedAssets::with_rows`. The renderer keeps the entity slots and bucket membership when a row changes.
  The exit's scene follows this route with a separate row for each of its authored entity meshes.
  [Cooked meshes on entities](COOKED-MESH-ROWS.md)
- **Textures and volumes for another pass.** Declare the logical name and texture dimension in
  `CookedConfig::leased`, pass `CookedAssets::lease()` to the contribution, and sample the offered views during
  that frame. Follow the lease's device identity, serial and submission rules when retaining bindings or history.
  [Sampling cooked products](COOKED-LEASES.md)

## Ambient occlusion

Set `SyntheticScene::ambient_occlusion` before preparing a 3D scene. The request selects a
radius in metres and a preferred method.

```rust
use thrum_render::capabilities::{AmbientOcclusionMethod, AmbientOcclusionRequest};

scene.ambient_occlusion = AmbientOcclusionRequest::Radius {
    metres: 1.0,
    preferred: AmbientOcclusionMethod::ScreenSpace,
};
```

Screen-space occlusion is available on the portable recipe, Apple tile and Chrome WebGPU.
It darkens indirect light where nearby visible opaque surfaces meet. A traced preference uses
ray queries on Apple tile when admitted. If preparation or ray admission fails, the scene uses
screen-space occlusion at the requested radius and reports the reason. Read the active method,
request and fallback reason from `FrameHost::ambient_occlusion_selection()`.

Set `scene.ambient_occlusion = AmbientOcclusionRequest::Off` to prepare a scene without ambient
occlusion. This is the engine default. The V1 showcase valley and exit scene both request
screen-space occlusion at 1 metre.
