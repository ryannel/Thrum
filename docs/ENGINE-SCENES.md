# Write an engine scene

An engine scene is written against the engine's own crates. Write one when you work on the engine and
[the public SDK](sdk/README.md) does not reach the feature yet, or to show a feature on its own. Make a game with the SDK.
What an engine scene gives you, and the SDK's 3D does not yet, is the whole standard look, cooked glTF models, clouds,
water and lamps.

## Start from the nearest one

| You want | Start from |
|---|---|
| A lit 3D scene under the sky | [The starter](../examples/starter/README.md): `./dev starter`, then its steps for a scene of your own |
| A small subject with its own material | [The lighthouse](../examples/lighthouse/README.md) or [the stones](../examples/stones/README.md) |
| Water | `examples/water` |
| A reflection or a second camera | `examples/mirror` |
| Sprites in 2D | `examples/crowd-2d-view`, with [the sprite page](SPRITE-SCENES.md) |
| A match between machines, in windows | `examples/match-proof`, with [the session page](SESSION.md) |

`./dev scene <folder>` builds the scene and the cooker, cooks the folder's `assets/`, watches them and opens the window.
`--web` serves the same source to Chrome. A 3D scene needs no more than the sky kit, `thrum_app::sky`: controls, a camera,
meshes and a look. The starter's README teaches it, with reloading, parameters, pictures without a window and the frame
profiler.

`examples/v1-game` is not a place to start. It is the engine's proving ground, and its content is frozen because checks
compare against it.

## When the kit is not enough

Implement `thrum_app::Game` yourself when you need your own world, renderer source or interface. `prepare` receives the
open device and returns a prepared `FrameHost`. Two things are then yours that the kit does for you:

- **Take the standard look.** Give `Look::standard()` to the scene with `Look::request`, to each view with `Look::dress`
  and to the atmosphere with `Look::light`, and return its `hardware_requests` and `prefer_apple_tile_with` from your
  `Game`. A bare `SyntheticScene` has no occlusion, bounced light, reflections or bloom, and nothing says so.
- **Answer every hook your scene needs.** One you leave at its default does nothing.

## Draw cooked assets

- **Placed models.** Build a `CookedConfig::new(source, meshes)` with `MeshPlacement::model(name)` for a glTF that wears its
  own materials, or `MeshPlacement::new(mesh, texture)` for one you dress. Names are paths under the source folder without
  extensions, and transforms are in metres. Attach one `CookedAssets` to the host as a contribution.
- **Meshes on moving entities.** Prepare a `CookedRows` with one name for each entity slot, give its `selection` to the
  scene, and pass the same rows to `CookedAssets::with_rows`.
  [How cooked rows work](plans/CONTENT-LOOP/DESIGN.md#entity-geometry-lives-in-an-arena-that-never-moves)
- **A texture or volume for a pass of your own.** Name it in `CookedConfig::leased`, and hand `CookedAssets::lease()` to the
  contribution that reads it. [The rules of a lease](plans/CONTENT-LOOP/DESIGN.md#a-borrowed-texture-is-a-lease)
- **Your own GPU work.** [Write a scene effect](EFFECTS.md).

## Edit the proving ground's valley while it runs

The valley's assets do not go through `./dev scene`. Watch a copy, so that the frozen ones stay as they are:

```sh
mkdir -p tmp/my-valley
cp -R examples/v1-game/assets/showcase tmp/my-valley/source
./dev cargo run -p thrum-cook -- watch tmp/my-valley/source tmp/my-valley/store --serve 127.0.0.1:7878
```

When the watcher reports its first publication, open the valley from a second terminal:

```sh
THRUM_ASSET_STORE=tmp/my-valley/store THRUM_SCENE=valley THRUM_VALLEY_MESHES=on \
  THRUM_RECONSTRUCTION=taau ./dev cargo run --release -p v1-game
```

For Chrome, run `sh examples/v1-game/web/build.sh`, serve `target/v1-game-web` on `127.0.0.1:8765`, and open
`http://127.0.0.1:8765/?assets=http%3A%2F%2F127.0.0.1%3A7878&meshes=on&reconstruction=taau`.

Save `ground.png` or `rock.gltf` in the copy, and the running valley changes. A bad file is named in the watcher's terminal,
and the last good version stays on screen. An edit saved as several files can show a mixture until the last one arrives.
