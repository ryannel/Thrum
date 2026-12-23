# Publish an engine scene as a web page

A release page shows one engine scene to a visitor: a picture at once, the size of the download, a start button, progress,
the scene with its quality choice, and a film where the scene can't run. `thrum-cook release-folder` writes the page and
the scene as static files that any host can serve, under any path. A game made with the SDK uses
[`thrum export --web`](sdk/ship.md) instead.
[The design](plans/PLATFORM-RUNTIME-WEB/DESIGN.md#the-release-page) says why the page works as it does.

## Make the folder

```sh
./dev scene examples/water --web     # builds the scene and cooks its store; stop it once it prints SCENE_URL
target/release/thrum-cook release-folder \
  tests/fixtures/platform-runtime-web/water/release.json \
  target/scenes/water-scene/web out/water --store target/scenes/water-scene/store
```

The arguments are the description, the folder with the scene's bound Wasm and scripts, and the folder to write. The command
prints the bytes the start needs and the most that may follow. An older release folder at the output is replaced whole,
with anything you added inside its own folders. A folder holding something else beside `index.html` is refused.

The host must send `.wasm` as `application/wasm`, and an `ETag` or a lifetime. Only `index.html` ever changes under its
name, so a host may let everything else be kept for a year.

## Describe the scene

The description is a JSON file. Its paths are relative to it, except the scripts and the Wasm, which are names in the bound
folder. An unknown field is refused.

| Field | What it is |
|---|---|
| `title`, `poster`, `film` | The title, the first picture, and the film shown where the scene can't run |
| `launch` | Launch parameters the scene reads from the page's address, such as `{"wake": "calm"}` |
| `entry`, `wasm` | The script the page opens and the Wasm. Leave them out for a scene built by `./dev scene` |
| `scripts` | Other scripts the entry imports or the scene loads, such as a worker |
| `data` | The scene's own files: their `folder`, those the first picture waits for (`start`) and those that may follow (`later`) |
| `quality` | The key of the `control` that holds the quality presets, and the `recommended` choice |
| `words` | An `html` file shown beneath the scene from the first load, and a `script` for it |

The script of the words exports a default function, called at the first picture as
`words(page, { element, canvas, bindControls })`. `page` is the scene's page object.
[The ring of stones](../examples/release-page/README.md) has one. Change quality from it through `page.edit_control`, and
the page warns the visitor first: a preset's first use can hold the page still for seconds.

## A scene that fetches its own data

A scene registered with `thrum_app::sky::run` needs only the description. One with data of its own exports
`create_game_scene(canvas, store, files)`, where `store` and `files` are addresses. It must:

- read its store with `thrum_app::web::read_exported_store`, and give the result to `thrum_app::sky::use_store` if it builds
  a `SkyGame` with cooked meshes;
- set the canvas's pixel size itself if the page's choice is wrong for it;
- return a page object with the calls `export_page_methods!` writes. If its content arrives after it is prepared, answer
  `Game::content_drawn`, or the poster lifts on an empty scene;
- not throw when a later file fails to arrive.

## Check it

`node --test scripts/test_release_page.mjs` runs the page's logic with no browser. `node scripts/check_release_page.mjs`
opens release folders in hardware Chrome and checks what each visit downloads.
`node scripts/record_release_page.mjs --built <folder>` records what a visitor sees, and `--pictures <scene>` takes a poster
and a film.
